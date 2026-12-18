//! Auto Fish: each bite reeled in and the rod cast again, as the right mouse button does. The bite
//! is the server's own (the hook's DATA_BITING), as a player sees the bobber plunge.
//!
//! Options: random catch and recast delays, casting without the player's first cast and taking a
//! rod from the hotbar, a recast after a cast with no bite, and anti-break.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "auto_fish";

pub fn info() -> Info {
    Info::new(ID, "Auto Fish", Category::Player, "Reels in each bite and casts again.")
        .bind("f6")
        .setting(Setting::int("catch_min", "Catch delay min", 2, 0, 20).unit(" ticks").group("Delays"))
        .setting(Setting::int("catch_max", "Catch delay max", 6, 0, 30).unit(" ticks").group("Delays"))
        .setting(Setting::int("recast_min", "Recast delay min", 10, 0, 40).unit(" ticks").group("Delays"))
        .setting(Setting::int("recast_max", "Recast delay max", 18, 0, 60).unit(" ticks").group("Delays"))
        .setting(
            Setting::bool("auto_cast", "Auto cast", true)
                .help("Casts by itself, not only after the player's first cast."),
        )
        .setting(
            Setting::bool("auto_switch", "Auto switch", true)
                .help("Takes a rod from the hotbar.")
                .shown_when("auto_cast", &["on"]),
        )
        .setting(
            Setting::int("retry", "No bite retry", 60, 0, 300)
                .unit(" s")
                .help("A cast with no bite this long is cast again (0: never)."),
        )
        .setting(
            Setting::int("min_durability", "Anti break", 2, 0, 64)
                .help("A rod with this much durability left is not cast again."),
        )
}

/// The player's own fishing hook, as this tick sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    None,
    /// Out, flying or floating, nothing on it.
    Out,
    /// A fish bites.
    Biting,
    /// Caught on a mob, an item or a vehicle: the player's business.
    Hooked,
}

/// What the game tells each tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub active: bool,
    /// A fishing rod in either hand.
    pub rod: bool,
    /// That rod's durability left (`u32::MAX` for one that does not wear).
    pub durability: u32,
    pub line: Line,
}

/// What the game should do this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Nothing,
    /// Use the rod: reel in.
    Reel,
    /// Use the rod: cast.
    Cast,
    /// The rod is nearly broken: stopped.
    RodWorn,
}

/// The options as the fisher takes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub catch: (u32, u32),
    pub recast: (u32, u32),
    pub auto_cast: bool,
    /// Ticks without a bite before casting again (0: never).
    pub stale: u32,
    pub min_durability: u32,
}

impl Default for Options {
    fn default() -> Options {
        Options { catch: (2, 6), recast: (10, 18), auto_cast: true, stale: 1200, min_durability: 2 }
    }
}

impl Options {
    pub fn from(r: &Registry) -> Options {
        let range = |a: &str, b: &str| {
            let (x, y) = (r.int(ID, a).max(0) as u32, r.int(ID, b).max(0) as u32);
            (x.min(y), x.max(y))
        };
        Options {
            catch: range("catch_min", "catch_max"),
            recast: range("recast_min", "recast_max"),
            auto_cast: r.bool(ID, "auto_cast"),
            stale: r.int(ID, "retry").max(0) as u32 * 20,
            min_durability: r.int(ID, "min_durability").max(0) as u32,
        }
    }
}

/// Ticks to wait for the server's answer to a reel-in or a cast before giving up.
const ANSWER: u32 = 40;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    /// Waits for a cast (the player's, or its own with Auto cast).
    #[default]
    Idle,
    Watching {
        ticks: u32,
    },
    Reeling {
        left: u32,
    },
    Reeled {
        ticks: u32,
        caught: bool,
    },
    Recasting {
        left: u32,
    },
    Casting {
        ticks: u32,
    },
}

/// The fisher: one step a tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fisher {
    phase: Phase,
    /// Catches since it started.
    pub caught: u32,
    seed: u32,
}

impl Fisher {
    fn roll(&mut self, (lo, hi): (u32, u32)) -> u32 {
        // xorshift: spread enough for a reaction time.
        self.seed = if self.seed == 0 { 0x9E37_79B9 } else { self.seed };
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        lo + self.seed % (hi - lo + 1)
    }

    pub fn step(&mut self, o: &Options, seen: Seen) -> Act {
        if !seen.active || !seen.rod {
            self.phase = Phase::Idle;
            return Act::Nothing;
        }
        let worn = seen.durability <= o.min_durability;
        let (phase, act) = match self.phase {
            Phase::Idle => match seen.line {
                Line::Out | Line::Biting => (self.watch(o, seen.line), Act::Nothing),
                Line::None if o.auto_cast && !worn => (Phase::Casting { ticks: 0 }, Act::Cast),
                _ => (Phase::Idle, Act::Nothing),
            },
            Phase::Watching { ticks } => match seen.line {
                Line::None | Line::Hooked => (Phase::Idle, Act::Nothing),
                Line::Biting => (self.watch(o, Line::Biting), Act::Nothing),
                Line::Out if o.stale > 0 && ticks + 1 >= o.stale => {
                    (Phase::Reeled { ticks: 0, caught: false }, Act::Reel)
                }
                Line::Out => (Phase::Watching { ticks: ticks + 1 }, Act::Nothing),
            },
            Phase::Reeling { left } => match seen.line {
                Line::None | Line::Hooked => (Phase::Idle, Act::Nothing),
                Line::Out => (Phase::Watching { ticks: 0 }, Act::Nothing),
                Line::Biting if left <= 1 => (Phase::Reeled { ticks: 0, caught: true }, Act::Reel),
                Line::Biting => (Phase::Reeling { left: left - 1 }, Act::Nothing),
            },
            Phase::Reeled { ticks, caught } => match seen.line {
                Line::None => {
                    self.caught += u32::from(caught);
                    let left = self.roll(o.recast).max(1);
                    (Phase::Recasting { left }, Act::Nothing)
                }
                _ if ticks + 1 >= ANSWER => (Phase::Idle, Act::Nothing),
                _ => (Phase::Reeled { ticks: ticks + 1, caught }, Act::Nothing),
            },
            Phase::Recasting { left } => match seen.line {
                Line::Out | Line::Biting => (self.watch(o, seen.line), Act::Nothing),
                Line::Hooked => (Phase::Idle, Act::Nothing),
                Line::None if left > 1 => (Phase::Recasting { left: left - 1 }, Act::Nothing),
                Line::None if worn => (Phase::Idle, Act::RodWorn),
                Line::None => (Phase::Casting { ticks: 0 }, Act::Cast),
            },
            Phase::Casting { ticks } => match seen.line {
                Line::Out | Line::Biting => (self.watch(o, seen.line), Act::Nothing),
                Line::Hooked => (Phase::Idle, Act::Nothing),
                Line::None if ticks + 1 >= ANSWER => (Phase::Recasting { left: 20 }, Act::Nothing),
                Line::None => (Phase::Casting { ticks: ticks + 1 }, Act::Nothing),
            },
        };
        self.phase = phase;
        act
    }

    fn watch(&mut self, o: &Options, line: Line) -> Phase {
        if line == Line::Biting {
            Phase::Reeling { left: self.roll(o.catch).max(1) }
        } else {
            Phase::Watching { ticks: 0 }
        }
    }
}

/// The hotbar slot of the rod to take (`rods`: each hotbar slot's rod durability, if a rod).
pub fn best_rod(rods: &[Option<u32>], min_durability: u32) -> Option<usize> {
    rods.iter()
        .enumerate()
        .filter_map(|(i, d)| d.filter(|d| *d > min_durability).map(|d| (d, i)))
        .max_by_key(|(d, i)| (*d, std::cmp::Reverse(*i)))
        .map(|(_, i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(line: Line) -> Seen {
        Seen { active: true, rod: true, durability: 60, line }
    }

    #[test]
    fn casts_reels_after_a_delay_in_range_and_casts_again() {
        let o = Options { catch: (3, 3), recast: (5, 5), ..Options::default() };
        let mut f = Fisher::default();
        assert_eq!(f.step(&o, seen(Line::None)), Act::Cast, "auto cast");
        assert_eq!(f.step(&o, seen(Line::Out)), Act::Nothing);
        let acts: Vec<Act> = (0..4).map(|_| f.step(&o, seen(Line::Biting))).collect();
        assert_eq!(acts, [Act::Nothing, Act::Nothing, Act::Nothing, Act::Reel], "three ticks after the bite is seen");
        assert_eq!(f.step(&o, seen(Line::None)), Act::Nothing);
        let acts: Vec<Act> = (0..5).map(|_| f.step(&o, seen(Line::None))).collect();
        assert_eq!(acts.last(), Some(&Act::Cast));
        assert_eq!(f.caught, 1);
    }

    #[test]
    fn without_auto_cast_it_waits_and_a_worn_rod_stops_it() {
        let o = Options { auto_cast: false, ..Options::default() };
        let mut f = Fisher::default();
        assert_eq!(f.step(&o, seen(Line::None)), Act::Nothing);
        let o = Options { recast: (1, 1), catch: (1, 1), ..Options::default() };
        let mut f = Fisher::default();
        f.step(&o, seen(Line::Biting));
        assert_eq!(f.step(&o, seen(Line::Biting)), Act::Reel);
        f.step(&o, Seen { durability: 2, ..seen(Line::None) });
        assert_eq!(f.step(&o, Seen { durability: 2, ..seen(Line::None) }), Act::RodWorn);
    }

    #[test]
    fn delays_stay_in_range_and_the_best_rod_is_taken() {
        let mut f = Fisher::default();
        for _ in 0..200 {
            let d = f.roll((4, 9));
            assert!((4..=9).contains(&d));
        }
        assert_eq!(best_rod(&[None, Some(10), Some(50), Some(1)], 2), Some(2));
        assert_eq!(best_rod(&[Some(2)], 2), None);
    }
}
