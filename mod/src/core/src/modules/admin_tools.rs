//! Admin Tools: op-only creative helpers for your own server — a fireball storm aimed where you
//! look (count, spread, speed, power, aim) and an airstrike that rains fireballs on a point (count,
//! radius, height, power, target). Each is a batch of `/summon minecraft:fireball` commands, one a
//! tick, so they need command permission.
//!
//! There is deliberately no "force OP" (spraying passwords at a login plugin to seize operator):
//! it is an attack on a server's accounts, not a creative helper.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "admin_tools";

pub fn info() -> Info {
    Info::new(ID, "Admin Tools", Category::Server, "Op-only fireball storms and airstrikes on your own server.")
        .setting(Setting::int("storm_count", "Count", 12, 1, 256).group("Fireball Storm"))
        .setting(Setting::float("storm_spread", "Spread", 8.0, 0.0, 90.0, 1.0).unit("°").group("Fireball Storm"))
        .setting(Setting::float("storm_speed", "Speed", 1.8, 0.1, 10.0, 0.1).group("Fireball Storm"))
        .setting(Setting::int("storm_power", "Power", 3, 0, 127).group("Fireball Storm"))
        .setting(Setting::float("storm_distance", "Spawn distance", 2.0, 0.5, 16.0, 0.5).group("Fireball Storm"))
        .setting(Setting::choice("storm_aim", "Aim", &["cone", "look", "ring"], "cone").group("Fireball Storm"))
        .setting(Setting::int("strike_count", "Count", 24, 1, 256).group("Airstrike"))
        .setting(Setting::float("strike_radius", "Radius", 12.0, 0.0, 96.0, 1.0).group("Airstrike"))
        .setting(Setting::float("strike_height", "Height", 48.0, 8.0, 256.0, 4.0).group("Airstrike"))
        .setting(Setting::float("strike_speed", "Fall speed", 2.0, 0.1, 10.0, 0.1).group("Airstrike"))
        .setting(Setting::int("strike_power", "Power", 4, 0, 127).group("Airstrike"))
        .setting(Setting::int("delay", "Delay", 1, 0, 20).unit(" ticks").group("Airstrike"))
}

/// A unit 3-vector.
pub type V3 = [f64; 3];

fn norm(v: V3) -> V3 {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1e-9 { [0.0, 0.0, 1.0] } else { [v[0] / l, v[1] / l, v[2] / l] }
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The look direction for yaw/pitch in degrees (Minecraft's convention).
pub fn look_dir(yaw: f32, pitch: f32) -> V3 {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// The storm settings read from the registry.
pub struct Storm {
    pub count: i64,
    pub spread: f64,
    pub speed: f64,
    pub power: i64,
    pub distance: f64,
    pub aim: &'static str,
}

/// The airstrike settings read from the registry.
pub struct Strike {
    pub count: i64,
    pub radius: f64,
    pub height: f64,
    pub speed: f64,
    pub power: i64,
}

/// One fireball of a storm from `eye`, looking `look`, aimed the `i`th of `total`. `rng` gives the
/// cone's jitter (two values in -1..1).
pub fn fireball_command(eye: V3, look: V3, i: i64, total: i64, s: &Storm, rng: impl Fn() -> f64) -> String {
    let look = norm(look);
    let dir = norm(direction(look, i, total, s, rng));
    let motion = [dir[0] * s.speed, dir[1] * s.speed, dir[2] * s.speed];
    let pos = [eye[0] + look[0] * s.distance, eye[1] + look[1] * s.distance, eye[2] + look[2] * s.distance];
    summon(pos, s.power, dir, motion)
}

fn direction(look: V3, i: i64, total: i64, s: &Storm, rng: impl Fn() -> f64) -> V3 {
    let spread = s.spread.to_radians();
    if spread <= 0.0 || s.aim == "look" {
        return look;
    }
    let (yaw, pitch) = if s.aim == "ring" {
        let angle = std::f64::consts::TAU * i as f64 / total.max(1) as f64;
        (angle.cos() * spread, angle.sin() * spread)
    } else {
        ((rng() * 2.0 - 1.0) * spread, (rng() * 2.0 - 1.0) * spread)
    };
    let mut right = norm(cross(look, [0.0, 1.0, 0.0]));
    if right[0] * right[0] + right[1] * right[1] + right[2] * right[2] < 1e-4 {
        right = [1.0, 0.0, 0.0];
    }
    let up = norm(cross(right, look));
    [
        look[0] + right[0] * yaw.sin() + up[0] * pitch.sin(),
        look[1] + right[1] * yaw.sin() + up[1] * pitch.sin(),
        look[2] + right[2] * yaw.sin() + up[2] * pitch.sin(),
    ]
}

/// One airstrike fireball on `center`, the `i`th of `total`. `rng` gives one value in 0..1.
pub fn airstrike_command(center: V3, i: i64, s: &Strike, rng: impl Fn() -> f64) -> String {
    let angle = if s.count <= 1 { 0.0 } else { std::f64::consts::TAU * i as f64 / s.count as f64 };
    let distance = if s.radius <= 0.0 { 0.0 } else { rng().sqrt() * s.radius };
    let pos = [center[0] + angle.cos() * distance, center[1] + s.height, center[2] + angle.sin() * distance];
    let v = -s.speed.abs();
    summon(pos, s.power, [0.0, v, 0.0], [0.0, v, 0.0])
}

fn summon(pos: V3, power: i64, p: V3, m: V3) -> String {
    format!(
        "/summon minecraft:fireball {:.2} {:.2} {:.2} {{ExplosionPower:{power}b,power:[{:.4},{:.4},{:.4}],Motion:[{:.4},{:.4},{:.4}]}}",
        pos[0], pos[1], pos[2], p[0], p[1], p[2], m[0], m[1], m[2]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storm_aims_along_the_look_when_spread_is_zero() {
        let s = Storm { count: 1, spread: 0.0, speed: 2.0, power: 3, distance: 2.0, aim: "cone" };
        let c = fireball_command([0.0, 64.0, 0.0], [0.0, 0.0, 1.0], 0, 1, &s, || 0.0);
        assert!(c.starts_with("/summon minecraft:fireball 0.00 64.00 2.00 "), "{c}");
        assert!(c.contains("Motion:[0.0000,0.0000,2.0000]"), "{c}");
    }

    #[test]
    fn airstrike_drops_from_above_the_centre() {
        let s = Strike { count: 1, radius: 0.0, height: 48.0, speed: 2.0, power: 4 };
        let c = airstrike_command([10.0, 64.0, -5.0], 0, &s, || 0.5);
        assert!(c.contains("10.00 112.00 -5.00"), "{c}");
        assert!(c.contains("Motion:[0.0000,-2.0000,0.0000]"), "{c}");
    }
}
