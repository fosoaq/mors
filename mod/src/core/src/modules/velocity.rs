//! Velocity: takes less knockback (knockback and explosions, each with a horizontal and a
//! vertical share).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "velocity";

pub fn info() -> Info {
    Info::new(ID, "Velocity", Category::Movement, "Cuts the knockback you take.")
        .setting(Setting::bool("knockback", "Knockback", true).help("From hits and arrows."))
        .setting(Setting::int("horizontal", "Horizontal", 0, 0, 100).unit("%").shown_when("knockback", &["on"]))
        .setting(Setting::int("vertical", "Vertical", 0, 0, 100).unit("%").shown_when("knockback", &["on"]))
        .setting(Setting::bool("explosions", "Explosions", true))
        .setting(
            Setting::int("explosion_horizontal", "Explosion horizontal", 0, 0, 100)
                .unit("%")
                .shown_when("explosions", &["on"]),
        )
        .setting(
            Setting::int("explosion_vertical", "Explosion vertical", 0, 0, 100)
                .unit("%")
                .shown_when("explosions", &["on"]),
        )
}

/// The speed after a push of `push` on top of `before`, kept to `h`% and `v`% of the push.
pub fn scaled(before: [f64; 3], push: [f64; 3], h: i64, v: i64) -> [f64; 3] {
    let (h, v) = (h as f64 / 100.0, v as f64 / 100.0);
    [before[0] + push[0] * h, before[1] + push[1] * v, before[2] + push[2] * h]
}

#[cfg(test)]
mod tests {
    #[test]
    fn shares() {
        assert_eq!(super::scaled([0.0; 3], [1.0, 0.4, -1.0], 0, 0), [0.0; 3]);
        assert_eq!(super::scaled([0.1, 0.0, 0.0], [1.0, 0.4, -1.0], 50, 100), [0.6, 0.4, -0.5]);
    }
}
