//! Notifier: tells you about players (totem pops with counts, visual range: players coming into
//! and leaving sight, pearls thrown).

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::HashMap;

pub const ID: &str = "notifier";

pub fn info() -> Info {
    Info::new(ID, "Notifier", Category::Client, "Tells you about totem pops and players coming into sight.")
        .safe()
        .setting(Setting::bool("pops", "Totem pops", true))
        .setting(Setting::bool("range", "Visual range", true).help("Players coming into and leaving render distance."))
        .setting(Setting::bool("leave", "Leaving too", true).shown_when("range", &["on"]))
        .setting(Setting::bool("friends", "Friends too", false))
}

/// The pops counted per player since they were last seen dying, and who was in sight.
#[derive(Clone, Debug, Default)]
pub struct Watcher {
    pub pops: HashMap<String, u32>,
    seen: Vec<String>,
    started: bool,
}

impl Watcher {
    /// A player popped a totem: the line to show.
    pub fn popped(&mut self, name: &str) -> String {
        let n = self.pops.entry(name.to_owned()).or_insert(0);
        *n += 1;
        let totems = crate::lang::trn(*n as usize, "{n} totem", "{n} totems");
        crate::lang::trf("{name} popped {totems}", &[("name", name), ("totems", &totems)])
    }

    /// A player died: their count ends.
    pub fn died(&mut self, name: &str) -> Option<String> {
        self.pops.remove(name).map(|n| {
            let totems = crate::lang::trn(n as usize, "{n} totem", "{n} totems");
            crate::lang::trf("{name} died after popping {totems}", &[("name", name), ("totems", &totems)])
        })
    }

    /// The players in sight this tick: who came, who left. Nothing on the first tick of a world.
    pub fn sight(&mut self, now: &[String]) -> (Vec<String>, Vec<String>) {
        let came = now.iter().filter(|n| !self.seen.contains(n)).cloned().collect();
        let left = self.seen.iter().filter(|n| !now.contains(n)).cloned().collect();
        self.seen = now.to_vec();
        if !self.started {
            self.started = true;
            return (Vec::new(), Vec::new());
        }
        (came, left)
    }

    pub fn reset(&mut self) {
        *self = Watcher::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pops_and_sight() {
        let mut w = Watcher::default();
        assert_eq!(w.popped("Steve"), "Steve popped 1 totem");
        assert_eq!(w.popped("Steve"), "Steve popped 2 totems");
        assert_eq!(w.died("Steve").as_deref(), Some("Steve died after popping 2 totems"));
        assert_eq!(w.died("Steve"), None);
        assert_eq!(w.sight(&["A".into()]), (vec![], vec![]), "the first look counts nobody as new");
        assert_eq!(w.sight(&["A".into(), "B".into()]), (vec!["B".into()], vec![]));
        assert_eq!(w.sight(&["B".into()]), (vec![], vec!["A".into()]));
    }
}
