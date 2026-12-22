//! Staff Alert: the server's staff, known by name or by a rank in the player list (`[Admin]`,
//! `Mod`, `Хелпер`…): who is online, who joins or leaves, who comes near.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::BTreeMap;

pub const ID: &str = "staff_alert";

pub const RANKS: &[&str] = &[
    "owner",
    "admin",
    "administrator",
    "mod",
    "moderator",
    "helper",
    "staff",
    "support",
    "builder",
    "dev",
    "владелец",
    "админ",
    "администратор",
    "модер",
    "модератор",
    "хелпер",
    "стафф",
    "саппорт",
];

pub fn info() -> Info {
    Info::new(
        ID,
        "Staff Alert",
        Category::Server,
        "Names the staff online and tells when they join, leave or come near.",
    )
    .on()
    .setting(Setting::list("names", "Names", &[]).help("Staff by name, whatever the list shows."))
    .setting(Setting::list("ranks", "Ranks", RANKS).help("Words of a staff rank in the player list's names."))
    .setting(Setting::float("near", "Near", 48.0, 8.0, 256.0, 8.0).unit(" m").help("Tells when staff come this close."))
    .setting(Setting::bool("list", "List on the HUD", true))
    .setting(Setting::bool("sound", "Sound", true))
}

/// A player of the list: name and the name the list shows (with the rank).
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub uuid: u128,
    pub name: String,
    pub shown: Option<String>,
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_lowercase())
}

/// Whether the player is staff: by name, or a rank word in the shown name that is not the name.
pub fn is_staff(p: &Player, names: &[String], ranks: &[String]) -> bool {
    if names.iter().any(|n| n.eq_ignore_ascii_case(&p.name)) {
        return true;
    }
    let Some(shown) = &p.shown else { return false };
    let name = p.name.to_lowercase();
    words(shown).filter(|w| *w != name).any(|w| ranks.iter().any(|r| r.to_lowercase() == w))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Joined(String),
    Left(String),
    Near { name: String, dist: f64 },
}

/// The staff seen, between looks.
#[derive(Default)]
pub struct Tracker {
    started: bool,
    online: BTreeMap<u128, String>,
    near: BTreeMap<u128, bool>,
}

impl Tracker {
    /// The staff on the list now, and where those in sight are (by UUID): the news.
    pub fn look(&mut self, staff: &[Player], sight: &[(u128, f64)], near: f64) -> Vec<Event> {
        let mut events = Vec::new();
        let now: BTreeMap<u128, String> = staff.iter().map(|p| (p.uuid, p.name.clone())).collect();
        if self.started {
            for (uuid, name) in &now {
                if !self.online.contains_key(uuid) {
                    events.push(Event::Joined(name.clone()));
                }
            }
            for (uuid, name) in &self.online {
                if !now.contains_key(uuid) {
                    events.push(Event::Left(name.clone()));
                }
            }
        }
        for (uuid, name) in &now {
            let dist = sight.iter().find(|(u, _)| u == uuid).map(|(_, d)| *d);
            let close = dist.is_some_and(|d| d <= near);
            let was = self.near.get(uuid).copied().unwrap_or(false);
            if close && !was {
                events.push(Event::Near { name: name.clone(), dist: dist.unwrap() });
            }
            // Out of reach only past a margin, so walking at the edge says nothing twice.
            let keep = close || (was && dist.is_some_and(|d| d <= near + 8.0));
            self.near.insert(*uuid, keep);
        }
        self.near.retain(|u, _| now.contains_key(u));
        self.online = now;
        self.started = true;
        events
    }

    pub fn online(&self) -> Vec<String> {
        let mut names: Vec<String> = self.online.values().cloned().collect();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(uuid: u128, name: &str, shown: Option<&str>) -> Player {
        Player { uuid, name: name.into(), shown: shown.map(String::from) }
    }

    #[test]
    fn staff_by_name_or_rank_word() {
        let ranks: Vec<String> = RANKS.iter().map(|s| s.to_string()).collect();
        let names = vec!["Notch".to_string()];
        assert!(is_staff(&p(1, "notch", None), &names, &ranks));
        assert!(is_staff(&p(2, "Bob", Some("[Admin] Bob")), &[], &ranks));
        assert!(is_staff(&p(3, "Ivan", Some("Модер | Ivan")), &[], &ranks));
        assert!(!is_staff(&p(4, "Admin", Some("Admin")), &[], &ranks), "a player named Admin is no rank");
        assert!(!is_staff(&p(5, "Steve", Some("[VIP] Steve")), &[], &ranks));
        assert!(!is_staff(&p(6, "Modder", Some("Modder")), &[], &ranks), "whole words only");
    }

    #[test]
    fn joins_leaves_and_coming_near_once() {
        let mut t = Tracker::default();
        let bob = p(2, "Bob", Some("[Admin] Bob"));
        assert!(t.look(std::slice::from_ref(&bob), &[], 48.0).is_empty(), "the first look is the list as it was");
        assert!(t.look(&[], &[], 48.0) == vec![Event::Left("Bob".into())]);
        assert!(t.look(std::slice::from_ref(&bob), &[], 48.0) == vec![Event::Joined("Bob".into())]);
        assert_eq!(
            t.look(std::slice::from_ref(&bob), &[(2, 30.0)], 48.0),
            vec![Event::Near { name: "Bob".into(), dist: 30.0 }]
        );
        assert!(t.look(std::slice::from_ref(&bob), &[(2, 52.0)], 48.0).is_empty(), "inside the margin: still near");
        assert!(t.look(std::slice::from_ref(&bob), &[(2, 60.0)], 48.0).is_empty());
        assert_eq!(t.look(&[bob], &[(2, 40.0)], 48.0).len(), 1, "near again after leaving the margin");
        assert_eq!(t.online(), vec!["Bob"]);
    }
}
