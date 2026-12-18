//! Fake Player: a stand-in only this client has, to aim and try modules on (name, health, copy of
//! your inventory; still, or moving as you moved a moment ago). The server never hears of it:
//! blows on it stay here.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::VecDeque;

pub const ID: &str = "fake_player";

/// Entity ids no server hands out soon.
pub const FIRST_ID: i32 = 1_900_000_000;

pub fn info() -> Info {
    Info::new(ID, "Fake Player", Category::Player, "A stand-in only you see, to try things on.")
        .safe()
        .setting(Setting::text("name", "Name", "MorsDummy"))
        .setting(Setting::float("health", "Health", 20.0, 1.0, 100.0, 1.0))
        .setting(Setting::bool("copy", "Wear your gear", true))
        .setting(
            Setting::choice("mode", "Mode", &["stand", "follow"], "stand")
                .help("Follow: your own steps, a moment later."),
        )
        .setting(Setting::int("delay", "Delay", 20, 2, 100).unit(" ticks").shown_when("mode", &["follow"]))
}

/// A player name the game can hold: its first 16 characters, or the default if none.
pub fn name(wanted: &str) -> String {
    let kept: String = wanted.chars().filter(|c| !c.is_control() && *c != '§').take(16).collect();
    if kept.trim().is_empty() { "MorsDummy".into() } else { kept }
}

/// Where the player was: feet, yaw, pitch.
pub type Step = ([f64; 3], f32, f32);

#[derive(Default)]
pub struct State {
    /// The stand-in's entity id and its uuid, while it stands.
    pub entity: Option<(i32, u128)>,
    /// Stand-ins made so far (each takes a new id).
    pub made: i32,
    /// Follow: the steps not yet walked.
    pub steps: VecDeque<Step>,
    /// A blow met it: it flinches next tick.
    pub struck: bool,
}

impl State {
    pub fn is(&self, id: i32) -> bool {
        self.entity.is_some_and(|e| e.0 == id)
    }

    /// Follow: this tick's step noted; the one `delay` ticks old, to be taken now.
    pub fn follow(&mut self, now: Step, delay: usize) -> Option<Step> {
        self.steps.push_back(now);
        let mut due = None;
        while self.steps.len() > delay {
            due = self.steps.pop_front();
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_following() {
        assert_eq!(name("a_very_long_name_indeed"), "a_very_long_name");
        assert_eq!(name("  "), "MorsDummy");
        let mut s = State::default();
        let at = |x: f64| ([x, 0.0, 0.0], 0.0, 0.0);
        assert_eq!(s.follow(at(0.0), 2), None);
        assert_eq!(s.follow(at(1.0), 2), None);
        assert_eq!(s.follow(at(2.0), 2), Some(at(0.0)));
        // A shorter delay catches up at once.
        assert_eq!(s.follow(at(3.0), 1), Some(at(2.0)));
    }
}
