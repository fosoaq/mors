//! Chest Stealer: takes everything out of an opened chest (delay, auto close, order, random
//! factor); only storage menus (chests, barrels, shulker boxes, dispensers), never a furnace or a
//! villager.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "chest_stealer";
pub const ORDERS: &[&str] = &["in_order", "random"];

pub fn info() -> Info {
    Info::new(ID, "Chest Stealer", Category::Player, "Takes the items out of chests you open.")
        .setting(Setting::int("delay", "Delay", 2, 0, 20).unit("ticks").help("Between two stacks."))
        .setting(Setting::int("start", "Start after", 3, 0, 40).unit("ticks").help("After the chest opens."))
        .setting(Setting::choice("order", "Order", ORDERS, "in_order"))
        .setting(
            Setting::bool("close", "Close when done", true)
                .help("Closes the chest once empty or the inventory is full."),
        )
        .setting(
            Setting::list("skip", "Leave items", &[])
                .of(crate::setting::Ids::Items)
                .help("Item ids left in the chest."),
        )
}

/// What the stealer remembers of the open chest.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stealer {
    /// Ticks since the chest opened (0 = none open).
    pub open: u32,
    /// Ticks since the last stack was taken.
    pub since: u32,
    /// A pseudo random number for the random order.
    pub seed: u64,
}

impl Stealer {
    /// One tick with a chest open (`open`): whether a stack is taken now.
    pub fn step(&mut self, open: bool, start: i64, delay: i64) -> bool {
        if !open {
            *self = Stealer { seed: self.seed, ..Stealer::default() };
            return false;
        }
        self.open = self.open.saturating_add(1);
        self.since = self.since.saturating_add(1);
        if i64::from(self.open) <= start || i64::from(self.since) <= delay {
            return false;
        }
        self.since = 0;
        true
    }

    /// The next slot to take of `full` (the container's slots holding something worth taking).
    pub fn pick(&mut self, full: &[usize], random: bool) -> Option<usize> {
        if full.is_empty() {
            return None;
        }
        if !random {
            return full.first().copied();
        }
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        Some(full[(self.seed >> 33) as usize % full.len()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_then_takes_each_delay() {
        let mut s = Stealer::default();
        let takes: Vec<bool> = (0..8).map(|_| s.step(true, 2, 1)).collect();
        assert_eq!(takes, [false, false, true, false, true, false, true, false]);
        assert!(!s.step(false, 2, 1));
        assert_eq!(s.open, 0);
        assert_eq!(s.pick(&[4, 7], false), Some(4));
        assert!(matches!(s.pick(&[4, 7], true), Some(4 | 7)));
        assert_eq!(s.pick(&[], true), None);
    }
}
