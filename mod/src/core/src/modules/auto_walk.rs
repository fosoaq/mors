//! Auto Walk: walks on its own (simple direction, stop on own input, forward only).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_walk";
pub const DIRECTIONS: &[&str] = &["forward", "backward", "left", "right"];

pub fn info() -> Info {
    Info::new(ID, "Auto Walk", Category::Movement, "Walks on its own.")
        .setting(Setting::choice("direction", "Direction", DIRECTIONS, "forward"))
        .setting(
            Setting::bool("stop_on_input", "Stop on input", false)
                .help("Turns itself off when you press a movement key."),
        )
        .setting(Setting::bool("jump", "Jump", false).help("Also holds jump (swims up, hops)."))
}

/// Which key it holds: `[forward, backward, left, right]`.
pub fn held(direction: &str) -> [bool; 4] {
    match direction {
        "backward" => [false, true, false, false],
        "left" => [false, false, true, false],
        "right" => [false, false, false, true],
        _ => [true, false, false, false],
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn directions() {
        assert_eq!(super::held("forward"), [true, false, false, false]);
        assert_eq!(super::held("right"), [false, false, false, true]);
        assert_eq!(super::held("bogus"), [true, false, false, false]);
    }
}
