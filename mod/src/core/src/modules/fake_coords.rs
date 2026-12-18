//! Fake Coords: the coordinates the F3 screen and the HUD show are not yours, so a screenshot or
//! a stream gives nothing away (offset, custom, frozen; fake Y). The offset is drawn anew each
//! time it is turned on, in whole regions, so chunk borders still line up.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "fake_coords";

pub fn info() -> Info {
    Info::new(ID, "Fake Coords", Category::Render, "Shows made-up coordinates in F3 and the HUD.")
        .setting(Setting::choice("mode", "Mode", &["offset", "custom", "frozen"], "offset"))
        .setting(Setting::bool("fake_y", "Fake Y", false).shown_when("mode", &["offset", "frozen"]))
        .setting(Setting::float("x", "X", 0.0, -30_000_000.0, 30_000_000.0, 1.0).shown_when("mode", &["custom"]))
        .setting(Setting::float("y", "Y", 64.0, -64.0, 320.0, 1.0).shown_when("mode", &["custom"]))
        .setting(Setting::float("z", "Z", 0.0, -30_000_000.0, 30_000_000.0, 1.0).shown_when("mode", &["custom"]))
}

/// Region-sized steps of the offset (whole region files, so chunks and sections line up).
const REGION: f64 = 512.0;

/// What one turning on drew: the offset, where the player was (custom starts there), the
/// frozen place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub offset: [f64; 3],
    pub anchor: [f64; 3],
    pub frozen: [f64; 3],
    pub drawn: bool,
}

impl State {
    /// A new draw from `seed` (any number), anchored at the real place `at`.
    pub fn draw(seed: u64, at: [f64; 3]) -> State {
        let mut x = seed | 1;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut span = |n: f64| (next() % (2 * n as u64 + 1)) as f64 - n;
        let offset = [span(20_000.0) * REGION, span(40.0), span(20_000.0) * REGION];
        let frozen = [span(10_000_000.0), span(100.0) + 100.0, span(10_000_000.0)];
        State { offset, anchor: at, frozen, drawn: true }
    }

    /// The place shown for the real place `p`.
    pub fn apply(&self, p: [f64; 3], mode: &str, fake_y: bool, custom: [f64; 3]) -> [f64; 3] {
        match mode {
            "custom" => [
                custom[0] + p[0] - self.anchor[0],
                custom[1] + p[1] - self.anchor[1],
                custom[2] + p[2] - self.anchor[2],
            ],
            "frozen" => [self.frozen[0], if fake_y { self.frozen[1] } else { p[1] }, self.frozen[2]],
            _ => [p[0] + self.offset[0], if fake_y { p[1] + self.offset[1] } else { p[1] }, p[2] + self.offset[2]],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes() {
        let s = State::draw(12345, [10.0, 64.0, 10.0]);
        let o = s.apply([1.0, 70.0, 2.0], "offset", false, [0.0; 3]);
        assert_eq!(o[1], 70.0);
        assert_eq!((o[0] - 1.0) % 512.0, 0.0);
        assert_eq!(s.apply([11.0, 65.0, 12.0], "custom", false, [100.0, 50.0, 100.0]), [101.0, 51.0, 102.0]);
        assert_eq!(s.apply([1.0, 2.0, 3.0], "frozen", false, [0.0; 3])[1], 2.0);
    }
}
