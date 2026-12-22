//! Flight: flies. Abilities: creative flight with a speed; Velocity: speed and vertical speed set
//! each tick; Glide; anti kick: a small drop every few seconds.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "flight";
pub const MODES: &[&str] = &["abilities", "velocity", "glide"];

pub fn info() -> Info {
    Info::new(ID, "Flight", Category::Movement, "Lets you fly.")
        .bind("f")
        .setting(
            Setting::choice("mode", "Mode", MODES, "abilities")
                .help("Abilities: creative flight. Velocity: moves as the keys say each tick. Glide: falls slowly."),
        )
        .setting(
            Setting::float("speed", "Speed", 1.0, 0.1, 10.0, 0.1)
                .unit("b/t")
                .help("Abilities: ×0.05 of it is the flight speed."),
        )
        .setting(
            Setting::float("vertical", "Vertical speed", 0.5, 0.05, 5.0, 0.05)
                .unit("b/t")
                .shown_when("mode", &["velocity"]),
        )
        .setting(Setting::float("fall", "Glide fall", 0.05, 0.0, 0.5, 0.01).unit("b/t").shown_when("mode", &["glide"]))
        .setting(
            Setting::bool("anti_kick", "Anti kick", true)
                .help("Drops a little every few seconds, so the server's fly check sees a fall."),
        )
        .setting(
            Setting::int("kick_every", "Anti kick every", 40, 10, 200).unit("ticks").shown_when("anti_kick", &["on"]),
        )
}

/// Velocity mode: the speed for this tick from the heading and the jump / sneak keys.
pub fn velocity(dir: (f64, f64), speed: f64, vertical: f64, up: bool, down: bool) -> (f64, f64, f64) {
    let y = match (up, down) {
        (true, false) => vertical,
        (false, true) => -vertical,
        _ => 0.0,
    };
    (dir.0 * speed, y, dir.1 * speed)
}

/// Anti kick: on this tick (counted while flying), the upward speed is pushed down this much.
pub fn kick_drop(tick: u64, every: i64) -> Option<f64> {
    (every > 0 && tick.is_multiple_of(every as u64) && tick > 0).then_some(-0.04)
}

#[cfg(test)]
mod tests {
    #[test]
    fn velocity_and_kick() {
        assert_eq!(super::velocity((1.0, 0.0), 2.0, 0.5, true, false), (2.0, 0.5, 0.0));
        assert_eq!(super::velocity((0.0, 0.0), 2.0, 0.5, true, true), (0.0, 0.0, 0.0));
        assert_eq!(super::kick_drop(40, 40), Some(-0.04));
        assert_eq!(super::kick_drop(41, 40), None);
        assert_eq!(super::kick_drop(0, 40), None);
    }
}
