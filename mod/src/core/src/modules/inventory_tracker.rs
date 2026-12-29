//! Inventory Tracker: every item other players were seen holding or wearing is remembered, so
//! `.inv <player>` tells what they carry now and what they had before.

use crate::module::{Category, Info};
use std::collections::BTreeMap;

pub const ID: &str = "inventory_tracker";

pub fn info() -> Info {
    Info::new(ID, "Inventory Tracker", Category::World, "Remembers what other players were seen with: .inv <player>.")
}

/// Players remembered at most, and items each.
pub const MAX_PLAYERS: usize = 256;
pub const MAX_ITEMS: usize = 64;

/// What each player (by name) was seen with, oldest first, and what they show now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub seen: BTreeMap<String, Vec<String>>,
    pub now: BTreeMap<String, Vec<String>>,
}

impl State {
    /// `name` shows `items` now (hands, then armor).
    pub fn saw(&mut self, name: &str, items: Vec<String>) {
        if !self.seen.contains_key(name) && self.seen.len() >= MAX_PLAYERS {
            return;
        }
        let seen = self.seen.entry(name.to_string()).or_default();
        for i in &items {
            if !seen.contains(i) && seen.len() < MAX_ITEMS {
                seen.push(i.clone());
            }
        }
        self.now.insert(name.to_string(), items);
    }

    /// `.inv <name>`'s lines.
    pub fn report(&self, name: &str) -> Vec<String> {
        let key = self.seen.keys().find(|k| k.eq_ignore_ascii_case(name));
        let Some(key) = key else { return vec![crate::lang::trf("Nothing seen on {name} yet", &[("name", name)])] };
        let short = |v: &[String]| {
            v.iter().map(|i| i.strip_prefix("minecraft:").unwrap_or(i).replace('_', " ")).collect::<Vec<_>>().join(", ")
        };
        let now = self.now.get(key).map(|v| short(v)).unwrap_or_default();
        let now_text = if now.is_empty() { crate::lang::tr("nothing").into_owned() } else { now };
        vec![
            crate::lang::trf("{name} now: {items}", &[("name", key), ("items", &now_text)]),
            crate::lang::trf("{name} seen with: {items}", &[("name", key), ("items", &short(&self.seen[key]))]),
        ]
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn remembers() {
        let mut s = super::State::default();
        s.saw("Steve", vec!["minecraft:diamond_sword".into()]);
        s.saw("Steve", vec!["minecraft:bow".into()]);
        let r = s.report("steve");
        assert_eq!(r[0], "Steve now: bow");
        assert_eq!(r[1], "Steve seen with: diamond sword, bow");
    }
}
