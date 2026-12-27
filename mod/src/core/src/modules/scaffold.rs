//! Scaffold: places blocks under you as you walk (blocks list with list mode, fast tower, tower
//! mode, air place, extend, keep Y via "only on ground", same Y, rotate, swing, auto switch, sneak
//! to go down, render).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "scaffold";
pub const LISTS: &[&str] = &["off", "whitelist", "blacklist"];

pub fn info() -> Info {
    Info::new(ID, "Scaffold", Category::World, "Places blocks under your feet as you walk.")
        .setting(Setting::choice("list", "List mode", LISTS, "off"))
        .setting(
            Setting::list("blocks", "Blocks", &[])
                .of(crate::setting::Ids::Blocks)
                .help("Block ids for the white- or blacklist."),
        )
        .setting(Setting::int("extend", "Extend", 0, 0, 5).unit("blocks").help("Places this far ahead along the walk."))
        .setting(Setting::bool("tower", "Tower", true).help("With Keep Y, holding jump still builds up."))
        .setting(Setting::bool("keep_y", "Keep Y", false).help("Stays at the height it started (jumping bridges)."))
        .setting(Setting::bool("down", "Sneak goes down", true).help("Holding sneak places a block lower."))
        .setting(
            Setting::bool("air_place", "Air place", false)
                .help("Places with nothing to place against (servers with an anticheat refuse)."),
        )
        .setting(Setting::bool("rotate", "Rotate", false).help("Tells the server you look at the block."))
        .setting(Setting::bool("swing", "Swing", true))
        .setting(Setting::bool("switch_back", "Switch back", true))
}

/// The positions to fill this tick: under the feet, then `extend` blocks along `dir`.
pub fn targets(feet: [i32; 3], y: i32, dir: [i32; 2], extend: i32) -> Vec<[i32; 3]> {
    let mut out = vec![[feet[0], y, feet[2]]];
    for k in 1..=extend {
        if dir == [0, 0] {
            break;
        }
        out.push([feet[0] + dir[0] * k, y, feet[2] + dir[1] * k]);
    }
    out
}

/// The walk's direction on the grid from the horizontal velocity, or none while standing.
pub fn direction(vx: f64, vz: f64) -> [i32; 2] {
    let sign = |v: f64| {
        if v > 0.03 {
            1
        } else if v < -0.03 {
            -1
        } else {
            0
        }
    };
    if vx.abs() >= vz.abs() { [sign(vx), 0] } else { [0, sign(vz)] }
}

#[derive(Default)]
pub struct State {
    /// The height Keep Y holds.
    pub y: Option<i32>,
    pub switched_from: Option<usize>,
    /// The feet's height last tick (the server may not have the newest yet).
    pub last_y: f64,
}

#[cfg(test)]
mod tests {
    #[test]
    fn ahead() {
        assert_eq!(super::direction(0.2, 0.05), [1, 0]);
        assert_eq!(super::direction(0.0, -0.2), [0, -1]);
        assert_eq!(super::targets([0, 64, 0], 63, [1, 0], 2), vec![[0, 63, 0], [1, 63, 0], [2, 63, 0]]);
    }
}
