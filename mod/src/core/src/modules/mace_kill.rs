//! Mace Kill: a mace blow lands with a fall the server believes, for the mace's smash damage
//! (the fall height, found free above you). It uses Criticals' hop by packets, one move a tick:
//! up the fall, down to just over the ground, the blow, then the ground; a smash resets the fall,
//! so landing costs nothing. On a server that refuses big moves the blow stays plain.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "mace_kill";

pub fn info() -> Info {
    Info::new(ID, "Mace Kill", Category::Combat, "Mace blows land with a long fall behind them.").setting(
        Setting::int("height", "Fall height", 22, 2, 80).unit(" m").help("Less if something is in the way above."),
    )
}

/// How high over the ground the move down ends (the blow goes from there).
pub const OVER: f64 = 0.5;

/// The hop's height for a fall of `fall`: the highest up to that whose place is free
/// (`free(dy)`: the player's box raised `dy` blocks touches nothing).
pub fn hop(fall: i64, free: impl Fn(i64) -> bool) -> Option<f64> {
    (3..=fall).rev().find(|&dy| free(dy)).map(|dy| dy as f64)
}

#[cfg(test)]
mod tests {
    #[test]
    fn highest_free() {
        assert_eq!(super::hop(22, |_| true), Some(22.0));
        assert_eq!(super::hop(22, |dy| dy < 10), Some(9.0));
        assert_eq!(super::hop(22, |_| false), None);
    }
}
