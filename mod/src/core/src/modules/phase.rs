//! Phase: walks through walls. Walls = blocks at or above your feet have no collision (the
//! floor stays; sneaking on the ground lets it go too). Clip = one move sent to the middle of
//! your block, slightly lower, then off. Modes made for specific anticheats are left out.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "phase";

pub fn info() -> Info {
    Info::new(ID, "Phase", Category::Movement, "Walks through walls.")
        .setting(Setting::choice("mode", "Mode", &["walls", "clip"], "walls"))
        .setting(
            Setting::bool("sink", "Sneak sinks", true)
                .shown_when("mode", &["walls"])
                .help("Sneaking on the ground falls through the floor."),
        )
        .setting(Setting::bool("setback_off", "Off on setback", true).help("Turns off when the server moves you back."))
}

/// Clip: the move sent (x, y, z) from the player's feet.
pub fn clip_to(position: [f64; 3]) -> [f64; 3] {
    [position[0].floor() + 0.5, position[1] - 0.078_400_001_52, position[2].floor() + 0.5]
}

#[cfg(test)]
mod tests {
    #[test]
    fn clip_goes_to_the_middle_and_down() {
        let c = super::clip_to([10.2, 64.0, -3.7]);
        assert_eq!([c[0], c[2]], [10.5, -3.5]);
        assert!(c[1] < 64.0 && c[1] > 63.9);
    }
}
