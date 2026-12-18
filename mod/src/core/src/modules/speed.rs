//! Speed: moves faster on the ground (Vanilla: a speed in blocks a second, or a multiplier as an
//! attribute modifier; Strafe; in liquids, while sneaking, on the ground only).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "speed";
pub const MODES: &[&str] = &["attribute", "strafe"];

pub fn info() -> Info {
    Info::new(ID, "Speed", Category::Movement, "Makes you move faster.")
        .setting(
            Setting::choice("mode", "Mode", MODES, "attribute")
                .help("Attribute: walking speed raised. Strafe: your speed set each tick, turning at once."),
        )
        .setting(
            Setting::float("multiplier", "Multiplier", 1.5, 1.0, 5.0, 0.05)
                .unit("×")
                .shown_when("mode", &["attribute"]),
        )
        .setting(Setting::float("bps", "Speed", 8.0, 1.0, 40.0, 0.5).unit("b/s").shown_when("mode", &["strafe"]))
        .setting(Setting::bool("ground_only", "Only on the ground", false).shown_when("mode", &["strafe"]))
        .setting(Setting::bool("liquids", "In liquids", false))
        .setting(Setting::bool("sneaking", "While sneaking", false))
}

/// Strafe: the horizontal speed for a heading of length `len` (0..1) at `bps` blocks a second.
pub fn strafe(dir: (f64, f64), bps: f64) -> (f64, f64) {
    let per_tick = bps / 20.0;
    (dir.0 * per_tick, dir.1 * per_tick)
}

#[cfg(test)]
mod tests {
    #[test]
    fn strafe_speed() {
        let (x, z) = super::strafe((0.0, 1.0), 20.0);
        assert_eq!((x, z), (0.0, 1.0));
    }
}
