//! Target Strafe: while Kill Aura fights, walking forward circles its target at a set distance,
//! the way round flipped with left and right (range, only while jumping / holding a key, speed).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "target_strafe";

pub fn info() -> Info {
    Info::new(ID, "Target Strafe", Category::Movement, "Circles Kill Aura's target as you walk forward.")
        .setting(Setting::float("radius", "Radius", 2.5, 0.5, 6.0, 0.25).unit("blocks"))
        .setting(Setting::float("speed", "Speed", 0.28, 0.05, 1.0, 0.01).unit("b/t"))
        .setting(
            Setting::float("range", "Range", 6.0, 2.0, 12.0, 0.5)
                .unit("blocks")
                .help("Only with the target this near."),
        )
}

/// The horizontal speed that moves a player at `me` round `target` at `radius`, a step of `speed`
/// along the circle (`clockwise` or not), pulled onto the circle as it goes.
pub fn velocity(me: [f64; 2], target: [f64; 2], radius: f64, speed: f64, clockwise: bool) -> [f64; 2] {
    let (dx, dz) = (me[0] - target[0], me[1] - target[1]);
    let angle = dz.atan2(dx) + if clockwise { -1.0 } else { 1.0 } * (speed / radius.max(0.1));
    let want = [target[0] + angle.cos() * radius, target[1] + angle.sin() * radius];
    let (wx, wz) = (want[0] - me[0], want[1] - me[1]);
    let len = (wx * wx + wz * wz).sqrt().max(1e-6);
    [wx / len * speed, wz / len * speed]
}

#[cfg(test)]
mod tests {
    #[test]
    fn steps_stay_near_the_circle() {
        let mut me = [3.0, 0.0];
        for _ in 0..200 {
            let v = super::velocity(me, [0.0, 0.0], 2.5, 0.28, false);
            assert!((v[0].hypot(v[1]) - 0.28).abs() < 1e-9);
            me = [me[0] + v[0], me[1] + v[1]];
        }
        let r = me[0].hypot(me[1]);
        assert!((r - 2.5).abs() < 0.3, "radius {r}");
    }
}
