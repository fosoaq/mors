//! Elytra Fly: steers a glide (horizontal and vertical speed, no falling, auto stop in water); a
//! glide still begins as the game's.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "elytra_fly";

pub fn info() -> Info {
    Info::new(ID, "Elytra Fly", Category::Movement, "Flies with the elytra where you look, without falling.")
        .setting(Setting::float("speed", "Speed", 1.8, 0.1, 5.0, 0.1).unit("b/t"))
        .setting(
            Setting::float("vertical", "Vertical speed", 0.8, 0.1, 3.0, 0.1)
                .unit("b/t")
                .help("Jump rises, sneak sinks."),
        )
        .setting(
            Setting::float("fall", "Fall", 0.0, 0.0, 0.2, 0.01)
                .unit("b/t")
                .help("Sinks this much when not steering up or down."),
        )
        .setting(
            Setting::bool("stop", "Hover without input", true).help("Stands still in the air when no key is held."),
        )
}

/// The speed for this tick: the look's horizontal direction times `speed` while moving, up or down
/// by the jump and sneak keys.
#[allow(
    clippy::too_many_arguments,
    reason = "a pure function over independent values; a parameter struct would only add noise"
)]
pub fn steer(
    heading: (f64, f64),
    moving: bool,
    up: bool,
    down: bool,
    speed: f64,
    vertical: f64,
    fall: f64,
    stop: bool,
    now: [f64; 3],
) -> [f64; 3] {
    let (x, z) = if moving {
        (heading.0 * speed, heading.1 * speed)
    } else if stop {
        (0.0, 0.0)
    } else {
        (now[0], now[2])
    };
    let y = match (up, down) {
        (true, false) => vertical,
        (false, true) => -vertical,
        _ => -fall,
    };
    [x, y, z]
}

#[cfg(test)]
mod tests {
    #[test]
    fn steering() {
        assert_eq!(super::steer((0.0, 1.0), true, false, false, 2.0, 1.0, 0.0, true, [0.0; 3]), [0.0, 0.0, 2.0]);
        assert_eq!(super::steer((0.0, 1.0), false, true, false, 2.0, 1.0, 0.0, true, [0.5, 0.0, 0.5]), [0.0, 1.0, 0.0]);
        assert_eq!(
            super::steer((0.0, 1.0), false, false, false, 2.0, 1.0, 0.05, false, [0.5, 0.0, 0.5]),
            [0.5, -0.05, 0.5]
        );
    }
}
