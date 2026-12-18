//! Rotation: holds your view (yaw lock: a set angle, or the nearest of the eight directions; pitch
//! lock).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "rotation";
pub const YAW: &[&str] = &["off", "snap", "angle"];

pub fn info() -> Info {
    Info::new(ID, "Rotation", Category::Player, "Locks where you face (for bridging, tunnelling, AFK farms).")
        .setting(
            Setting::choice("yaw", "Yaw", YAW, "snap")
                .help("Snap: the nearest of the eight directions. Angle: the one below."),
        )
        .setting(Setting::float("yaw_angle", "Yaw angle", 0.0, -180.0, 180.0, 1.0).shown_when("yaw", &["angle"]))
        .setting(Setting::bool("pitch", "Lock pitch", false))
        .setting(Setting::float("pitch_angle", "Pitch", 0.0, -90.0, 90.0, 1.0).shown_when("pitch", &["on"]))
}

/// The yaw held: snapped to 45° steps, kept close to `now` (no spin).
pub fn snap(now: f32) -> f32 {
    (now / 45.0).round() * 45.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn snaps() {
        assert_eq!(super::snap(50.0), 45.0);
        assert_eq!(super::snap(-100.0), -90.0);
        assert_eq!(super::snap(400.0), 405.0);
    }
}
