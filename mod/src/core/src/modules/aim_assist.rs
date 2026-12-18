//! Aim Assist: turns your view toward the nearest target, smoothly: entities, range, ignore walls,
//! priority, target body part, speed or instant, field of view, only while clicking.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "aim_assist";
pub const TARGETS: &[&str] = &["players", "hostile", "passive"];
pub const PARTS: &[&str] = &["head", "body", "feet"];

pub fn info() -> Info {
    Info::new(ID, "Aim Assist", Category::Combat, "Turns your aim toward the nearest target.")
        .setting(Setting::multi("targets", "Targets", TARGETS, &["players"]))
        .setting(Setting::float("range", "Range", 5.0, 1.0, 8.0, 0.5).unit("blocks"))
        .setting(Setting::int("fov", "FOV", 90, 10, 360).unit("°").help("Only targets this close to where you look."))
        .setting(
            Setting::float("speed", "Speed", 0.3, 0.05, 1.0, 0.05)
                .help("Share of the way turned each tick (1 = at once)."),
        )
        .setting(Setting::choice("part", "Aim at", PARTS, "body"))
        .setting(Setting::bool("walls", "Through walls", false))
        .setting(Setting::bool("only_attack", "Only while attacking", false))
}

/// The yaw and pitch from `eye` toward `to`.
pub fn angles(eye: [f64; 3], to: [f64; 3]) -> (f32, f32) {
    let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
    let yaw = (-d[0].atan2(d[2])).to_degrees();
    let pitch = (-d[1].atan2((d[0] * d[0] + d[2] * d[2]).sqrt())).to_degrees();
    (yaw as f32, pitch as f32)
}

/// The difference between two yaws, in -180..180.
pub fn wrap(d: f32) -> f32 {
    let d = d.rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// One tick's turn from (`yaw`, `pitch`) toward (`ty`, `tp`): `speed` of the way.
pub fn step(yaw: f32, pitch: f32, ty: f32, tp: f32, speed: f32) -> (f32, f32) {
    (yaw + wrap(ty - yaw) * speed, (pitch + (tp - pitch) * speed).clamp(-90.0, 90.0))
}

/// The height on a target's box to aim at.
pub fn part_y(part: &str, min_y: f64, max_y: f64) -> f64 {
    match part {
        "head" => max_y - 0.15 * (max_y - min_y),
        "feet" => min_y + 0.1,
        _ => (min_y + max_y) / 2.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aims() {
        let (y, p) = angles([0.0, 0.0, 0.0], [0.0, 0.0, 5.0]);
        assert!(y.abs() < 1e-3 && p.abs() < 1e-3);
        let (y, _) = angles([0.0, 0.0, 0.0], [-5.0, 0.0, 0.0]);
        assert!((y - 90.0).abs() < 1e-3);
        assert!((wrap(350.0) + 10.0).abs() < 1e-3);
        let (y, _) = step(170.0, 0.0, -170.0, 0.0, 0.5);
        assert!((wrap(y - 180.0)).abs() < 1e-3);
    }
}
