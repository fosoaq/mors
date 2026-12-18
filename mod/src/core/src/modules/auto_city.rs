//! Auto City: the blocks around an enemy in a hole are mined by packets, one at a time, so a
//! crystal can reach them (target range, break range, turn off). It digs through Packet Mine's
//! queue.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_city";

pub fn info() -> Info {
    Info::new(ID, "Auto City", Category::Combat, "Mines the blocks around an enemy in a hole.")
        .setting(Setting::float("target_range", "Target range", 6.0, 2.0, 12.0, 0.5).unit(" m"))
        .setting(Setting::float("break_range", "Break range", 4.5, 1.0, 6.0, 0.1).unit(" m"))
        .setting(Setting::bool("turn_off", "Turn off after one", true))
        .setting(Setting::bool("mobs", "Hostile mobs too", false))
}

/// The four blocks around the feet, nearest to `from` first.
pub fn sides(feet: [i32; 3], from: [f64; 3]) -> Vec<[i32; 3]> {
    let mut s: Vec<[i32; 3]> = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
        .iter()
        .map(|d| [feet[0] + d[0], feet[1], feet[2] + d[2]])
        .collect();
    let dist = |p: &[i32; 3]| (0..3).map(|a| (f64::from(p[a]) + 0.5 - from[a]).powi(2)).sum::<f64>();
    s.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn nearest_side_first() {
        let s = super::sides([0, 64, 0], [3.0, 64.5, 0.5]);
        assert_eq!(s[0], [1, 64, 0]);
        assert_eq!(s.len(), 4);
    }
}
