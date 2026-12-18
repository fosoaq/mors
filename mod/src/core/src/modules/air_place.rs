//! Air Place: places the held block in mid-air where you look (range, a ghost block shown).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "air_place";

pub fn info() -> Info {
    Info::new(ID, "Air Place", Category::World, "Places blocks in mid-air where you look.")
        .setting(Setting::float("range", "Range", 4.0, 1.0, 5.0, 0.5).unit("blocks"))
        .setting(Setting::int("delay", "Delay", 4, 0, 10).unit("ticks"))
}

/// The block `range` along the look from `eye`.
pub fn spot(eye: [f64; 3], yaw: f32, pitch: f32, range: f64) -> [i32; 3] {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let dir = [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()];
    std::array::from_fn(|i| (eye[i] + dir[i] * range).floor() as i32)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ahead() {
        assert_eq!(super::spot([0.5, 65.6, 0.5], 0.0, 0.0, 3.0), [0, 65, 3]);
    }
}
