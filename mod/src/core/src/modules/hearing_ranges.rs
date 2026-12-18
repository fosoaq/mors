//! Hearing Ranges: draws sculk sensor (8m), calibrated sculk sensor (16m), and warden (16m)
//! hearing rings/spheres in world geometry plus a HUD indicator when standing inside any zone.

use std::f64::consts::{PI, TAU};

use crate::module::{Category, Info};
use crate::setting::Setting;

pub const ID: &str = "hearing_ranges";

pub const SENSOR_RADIUS: i32 = 8;
pub const CALIBRATED_RADIUS: i32 = 16;
pub const WARDEN_RADIUS: i32 = 16;

pub fn info() -> Info {
    Info::new(
        ID,
        "Hearing Ranges",
        Category::Render,
        "Draws hearing circles/spheres around sculk sensors and wardens and warns when in range.",
    )
    .alias("sculk_ranges")
    .alias("warden_ranges")
    .safe()
    .setting(Setting::bool("sensors", "Sculk sensors (8m)", true))
    .setting(Setting::bool("calibrated", "Calibrated sensors (16m)", true))
    .setting(Setting::bool("wardens", "Wardens (16m)", true))
    .setting(
        Setting::bool("spheres", "3D spheres", false).help("Draw 3D spherical wireframes instead of ground rings."),
    )
    .setting(
        Setting::bool("hud", "HUD alert", true).help("Show how many sensors/wardens can currently hear your position."),
    )
    .setting(Setting::int("range", "Scan radius", 4, 2, 8).unit(" ch"))
    .setting(Setting::color("sensor_color", "Sensor colour", 0xb02dd4bf))
    .setting(Setting::color("warden_color", "Warden colour", 0xc0ef4444))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListenerKind {
    Sensor,
    Calibrated,
    Warden,
}

impl ListenerKind {
    pub fn radius(self) -> i32 {
        match self {
            Self::Sensor => SENSOR_RADIUS,
            Self::Calibrated => CALIBRATED_RADIUS,
            Self::Warden => WARDEN_RADIUS,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Listener {
    pub kind: ListenerKind,
    pub pos: [i32; 3],
    pub center: [f64; 3],
    pub radius: i32,
}

#[derive(Default)]
pub struct State {
    pub hearing_sensors: usize,
    pub hearing_wardens: usize,
}

pub fn heard(listener: [i32; 3], player_block: [i32; 3], radius: i32) -> bool {
    let dx = f64::from(listener[0] - player_block[0]);
    let dy = f64::from(listener[1] - player_block[1]);
    let dz = f64::from(listener[2] - player_block[2]);
    dx * dx + dy * dy + dz * dz <= f64::from(radius * radius)
}

pub fn segments(radius: f64) -> usize {
    ((radius * 4.0) as usize).clamp(24, 96)
}

pub fn ring(center: [f64; 3], radius: f64, seg: usize) -> Vec<([f64; 3], [f64; 3])> {
    let seg = seg.max(8);
    let mut out = Vec::with_capacity(seg);
    for i in 0..seg {
        let a0 = TAU * i as f64 / seg as f64;
        let a1 = TAU * (i + 1) as f64 / seg as f64;
        out.push((
            [center[0] + radius * a0.cos(), center[1], center[2] + radius * a0.sin()],
            [center[0] + radius * a1.cos(), center[1], center[2] + radius * a1.sin()],
        ));
    }
    out
}

pub fn sphere(
    center: [f64; 3],
    radius: f64,
    parallels: usize,
    meridians: usize,
    seg: usize,
) -> Vec<([f64; 3], [f64; 3])> {
    let seg = seg.max(8);
    let at = |lat: f64, lon: f64| {
        [
            center[0] + radius * lat.cos() * lon.cos(),
            center[1] + radius * lat.sin(),
            center[2] + radius * lat.cos() * lon.sin(),
        ]
    };
    let mut out = Vec::new();
    for k in 1..=parallels {
        let lat = -PI / 2.0 + PI * k as f64 / (parallels + 1) as f64;
        for i in 0..seg {
            out.push((at(lat, TAU * i as f64 / seg as f64), at(lat, TAU * (i + 1) as f64 / seg as f64)));
        }
    }
    let half = seg / 2;
    for m in 0..meridians {
        let lon = TAU * m as f64 / meridians as f64;
        for i in 0..half {
            let a = -PI / 2.0 + PI * i as f64 / half as f64;
            let b = -PI / 2.0 + PI * (i + 1) as f64 / half as f64;
            out.push((at(a, lon), at(b, lon)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hearing_distance_matches_minecraft_radius() {
        let s = [0, 64, 0];
        assert!(heard(s, [8, 64, 0], SENSOR_RADIUS));
        assert!(!heard(s, [8, 65, 0], SENSOR_RADIUS));
        assert!(heard(s, [16, 64, 0], CALIBRATED_RADIUS));
        assert!(!heard(s, [17, 64, 0], CALIBRATED_RADIUS));
    }

    #[test]
    fn ring_and_sphere_produce_segments() {
        assert_eq!(ring([0.0; 3], 8.0, 24).len(), 24);
        assert!(!sphere([0.0; 3], 8.0, 3, 4, 24).is_empty());
    }
}
