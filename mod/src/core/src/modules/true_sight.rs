//! True Sight: invisible players and mobs are drawn as if they weren't. Their name tags show
//! again too.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::BTreeSet;

pub const ID: &str = "true_sight";

pub fn info() -> Info {
    Info::new(ID, "True Sight", Category::Render, "Shows invisible players and mobs.")
        .setting(Setting::bool("players", "Players", true))
        .setting(Setting::bool("mobs", "Mobs", true))
}

/// The shared flags' invisible bit (`Entity.FLAG_INVISIBLE`).
pub const INVISIBLE: i8 = 0x20;

/// The entities True Sight shows that are really invisible: the game's own flag is cleared for
/// the frame's draw, so this is where the truth stays.
#[derive(Default)]
pub struct State {
    pub hidden: BTreeSet<u32>,
}

impl State {
    /// The server set `id`'s shared flags.
    pub fn flags(&mut self, id: u32, flags: i8) {
        if flags & INVISIBLE != 0 {
            self.hidden.insert(id);
        } else {
            self.hidden.remove(&id);
        }
    }

    pub fn is_hidden(&self, id: u32) -> bool {
        self.hidden.contains(&id)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn follows_the_flags() {
        let mut s = super::State::default();
        s.flags(4, 0x20 | 0x01);
        assert!(s.is_hidden(4));
        s.flags(4, 0x01);
        assert!(!s.is_hidden(4));
    }
}
