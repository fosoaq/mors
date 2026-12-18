//! Bow Aimbot: aims the drawn bow at the nearest target, with the arrow's drop and the target's
//! movement (range, entities, nametagged, pause on combat, predict, fov).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "bow_aimbot";

pub fn info() -> Info {
    Info::new(ID, "Bow Aimbot", Category::Combat, "Aims your drawn bow at the nearest target.")
        .setting(Setting::multi("targets", "Targets", crate::modules::aim_assist::TARGETS, &["players", "hostile"]))
        .setting(Setting::float("range", "Range", 40.0, 5.0, 100.0, 1.0).unit("blocks"))
        .setting(Setting::int("fov", "FOV", 120, 10, 360).unit("°"))
        .setting(Setting::bool("predict", "Predict", true).help("Leads a moving target."))
}

/// The arrow's speed after `ticks` of drawing (BowItem.getPowerForTime × 3).
pub fn speed(ticks: u32) -> f64 {
    let f = f64::from(ticks) / 20.0;
    ((f * f + f * 2.0) / 3.0).min(1.0) * 3.0
}

/// The pitch that drops an arrow of speed `v` onto a point `x` away and `y` higher (gravity
/// 0.05 a tick), the flat shot of the two; none out of reach.
pub fn pitch(x: f64, y: f64, v: f64) -> Option<f32> {
    pitch_with(x, y, v, 0.05)
}

/// `pitch` for a projectile falling `g` a tick; a straight line without gravity.
pub fn pitch_with(x: f64, y: f64, v: f64, g: f64) -> Option<f32> {
    if g <= 0.0 {
        return (x > 0.0 || y != 0.0).then(|| -(y.atan2(x)).to_degrees() as f32);
    }
    let v2 = v * v;
    let root = v2 * v2 - g * (g * x * x + 2.0 * y * v2);
    if root < 0.0 || x <= 0.0 {
        return None;
    }
    Some(-((v2 - root.sqrt()) / (g * x)).atan().to_degrees() as f32)
}

#[cfg(test)]
mod tests {
    #[test]
    fn arcs() {
        assert!((super::speed(20) - 3.0).abs() < 1e-9);
        let p = super::pitch(20.0, 0.0, 3.0).unwrap();
        assert!(p < 0.0 && p > -15.0);
        assert!(super::pitch(500.0, 0.0, 1.0).is_none());
    }
}
