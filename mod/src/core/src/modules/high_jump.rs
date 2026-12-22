//! High Jump: jumps higher (multiplier; the jump's speed raised as it leaves the ground).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "high_jump";

pub fn info() -> Info {
    Info::new(ID, "High Jump", Category::Movement, "Makes your jumps higher.")
        .setting(Setting::float("multiplier", "Multiplier", 1.5, 1.0, 5.0, 0.1).unit("×"))
}

/// The upward speed just after the player jumped off the ground (it was on the ground last tick
/// and now rises at a jump's speed).
pub fn boosted(was_on_ground: bool, on_ground: bool, vy: f64, multiplier: f64) -> Option<f64> {
    (was_on_ground && !on_ground && vy > 0.3).then_some(vy * multiplier)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_take_off() {
        assert_eq!(super::boosted(true, false, 0.42 - 0.08, 2.0), Some((0.42 - 0.08) * 2.0));
        assert_eq!(super::boosted(false, false, 0.4, 2.0), None);
        assert_eq!(super::boosted(true, false, 0.1, 2.0), None, "a step down, not a jump");
    }
}
