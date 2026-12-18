//! Bed Aura: in the Nether or the End, where a bed blows up when it is used, a bed placed by the
//! nearest enemy with its head where the blast hurts them most, then used (place range, target
//! range, min damage, max self damage, anti suicide, delay; the same blast as a respawn anchor's,
//! power 5, centred on the bed's head).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "bed_aura";

pub fn info() -> Info {
    Info::new(ID, "Bed Aura", Category::Combat, "Blows up beds at your enemies in the Nether and the End.")
        .setting(Setting::float("target_range", "Target range", 8.0, 3.0, 16.0, 0.5).unit(" m"))
        .setting(Setting::float("place_range", "Place range", 4.5, 1.0, 6.0, 0.1).unit(" m"))
        .setting(Setting::float("min_damage", "Minimum damage", 6.0, 0.0, 36.0, 0.5))
        .setting(Setting::float("max_self", "Maximum self damage", 8.0, 0.0, 36.0, 0.5))
        .setting(Setting::bool("anti_suicide", "Anti suicide", true))
        .setting(
            Setting::int("delay", "Delay", 2, 0, 20)
                .unit(" ticks")
                .help("Between placing a bed and using it, and after."),
        )
        .setting(Setting::bool("players", "Players", true).group("Targets"))
        .setting(Setting::bool("mobs", "Hostile mobs", false).group("Targets"))
}

/// The yaw that faces horizontal direction `d` (x, z), as the server turns a bed by the look.
pub fn yaw_of(d: [i32; 2]) -> f32 {
    match d {
        [0, 1] => 0.0,
        [-1, 0] => 90.0,
        [0, -1] => 180.0,
        _ => -90.0,
    }
}

/// The horizontal directions a bed may lie in, foot to head.
pub const FACINGS: [[i32; 2]; 4] = [[0, 1], [-1, 0], [0, -1], [1, 0]];

/// Where Bed Aura is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    /// Placed with its foot at the block; ticks to wait before using it.
    Placed([i32; 3], u32),
    /// Done; ticks before the next.
    Cooling(u32),
}

#[cfg(test)]
mod tests {
    #[test]
    fn yaws() {
        // The look's direction: -sin(yaw), cos(yaw).
        for d in super::FACINGS {
            let y = super::yaw_of(d).to_radians();
            assert_eq!((-y.sin()).round() as i32, d[0]);
            assert_eq!(y.cos().round() as i32, d[1]);
        }
    }
}
