//! Snap Tap: of two opposite movement keys held, the one pressed last wins (no standing still).

use crate::module::{Category, Info};

pub const ID: &str = "snap_tap";

pub fn info() -> Info {
    Info::new(ID, "Snap Tap", Category::Movement, "Of two opposite keys held, the last one pressed wins.")
}

/// Last pressed of a pair: `-1` the first, `1` the second, `0` neither.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pair {
    pub last: i8,
    held: (bool, bool),
}

impl Pair {
    /// The keys this tick; what they become.
    pub fn step(&mut self, a: bool, b: bool) -> (bool, bool) {
        if a && !self.held.0 {
            self.last = -1;
        }
        if b && !self.held.1 {
            self.last = 1;
        }
        self.held = (a, b);
        if a && b { (self.last < 0, self.last > 0) } else { (a, b) }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn last_wins() {
        let mut p = super::Pair::default();
        assert_eq!(p.step(true, false), (true, false));
        assert_eq!(p.step(true, true), (false, true), "B came second");
        assert_eq!(p.step(false, true), (false, true));
        assert_eq!(p.step(true, true), (true, false), "A pressed again");
    }
}
