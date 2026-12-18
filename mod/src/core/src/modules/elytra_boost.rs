//! Elytra Boost: speeds up a glide while forward is held, without fireworks; Elytra Fly takes over
//! the glide instead.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "elytra_boost";

pub fn info() -> Info {
    Info::new(ID, "Elytra Boost", Category::Movement, "Pushes your glide along where you look while forward is held.")
        .setting(Setting::float("push", "Push", 0.05, 0.01, 0.3, 0.01).unit("b/t²"))
        .setting(Setting::float("max", "Top speed", 2.0, 0.5, 5.0, 0.1).unit("b/t"))
}

/// The speed after a tick's push along `look`, never pushed past `max` (a faster glide is left).
pub fn boost(v: [f64; 3], look: [f64; 3], push: f64, max: f64) -> [f64; 3] {
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if speed >= max {
        return v;
    }
    let n = [v[0] + look[0] * push, v[1] + look[1] * push, v[2] + look[2] * push];
    let s = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if s > max { [n[0] / s * max, n[1] / s * max, n[2] / s * max] } else { n }
}

#[cfg(test)]
mod tests {
    #[test]
    fn capped() {
        let v = super::boost([1.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.5, 1.2);
        assert!((v[0] - 1.2).abs() < 1e-9);
        assert_eq!(super::boost([3.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.5, 1.2), [3.0, 0.0, 0.0]);
    }
}
