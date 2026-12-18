//! Air Jump: jumps again in the air, optionally keeping the level.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "air_jump";

pub fn info() -> Info {
    Info::new(ID, "Air Jump", Category::Movement, "Jumps in mid air.")
        .setting(Setting::bool("hold", "Hold to rise", false).help("Holding jump keeps jumping, not only each press."))
        .setting(
            Setting::bool("maintain", "Maintain level", false).help("Holding jump keeps your height (a floor of air)."),
        )
}

/// What Air Jump does with the upward speed this tick, if anything.
pub fn lift(on_ground: bool, pressed: bool, held: bool, hold: bool, maintain: bool, vy: f64) -> Option<f64> {
    if on_ground {
        return None;
    }
    if maintain && held {
        return Some(vy.max(0.0).min(crate::moves::JUMP));
    }
    (pressed || (hold && held && vy < 0.0)).then_some(crate::moves::JUMP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifts() {
        assert_eq!(lift(true, true, true, false, false, 0.0), None);
        assert_eq!(lift(false, true, true, false, false, -0.3), Some(0.42));
        assert_eq!(lift(false, false, true, false, false, -0.3), None);
        assert_eq!(lift(false, false, true, true, false, -0.3), Some(0.42));
        assert_eq!(lift(false, false, true, false, true, -0.3), Some(0.0));
    }
}
