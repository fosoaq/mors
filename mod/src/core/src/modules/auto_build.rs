//! Auto Build: builds a structure where you stand (a nether portal frame in front of you, lit when
//! it is done; a platform under you; blocks per tick). It turns itself off once built.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_build";

pub fn info() -> Info {
    Info::new(ID, "Auto Build", Category::World, "Builds a nether portal or a platform where you stand.")
        .setting(Setting::choice("mode", "Mode", &["portal", "platform"], "portal"))
        .setting(Setting::bool("light", "Light the portal", true).shown_when("mode", &["portal"]))
        .setting(Setting::int("size", "Platform size", 5, 1, 9).shown_when("mode", &["platform"]))
        .setting(
            Setting::list(
                "blocks",
                "Platform blocks",
                &["obsidian", "cobblestone", "stone", "netherrack", "dirt", "oak_planks"],
            )
            .of(crate::setting::Ids::Blocks)
            .shown_when("mode", &["platform"]),
        )
        .setting(Setting::int("per_tick", "Blocks per tick", 2, 1, 8))
}

/// The horizontal direction a yaw faces: south (+z) at 0, west (−x) at 90.
pub fn facing(yaw: f32) -> [i32; 2] {
    match (((yaw / 90.0).round() as i32) % 4 + 4) % 4 {
        0 => [0, 1],
        1 => [-1, 0],
        2 => [0, -1],
        _ => [1, 0],
    }
}

/// A portal's frame (4 wide, 5 tall, corners too so each block has one to lean on) two blocks
/// ahead of `feet` toward `dir`, in building order (bottom up); and the block to light it on.
pub fn portal(feet: [i32; 3], dir: [i32; 2]) -> (Vec<[i32; 3]>, [i32; 3]) {
    let base = [feet[0] + dir[0] * 2, feet[1], feet[2] + dir[1] * 2];
    // Across the view: the frame's own axis.
    let side = [dir[1], -dir[0]];
    let at = |a: i32, y: i32| [base[0] + side[0] * (a - 1), base[1] + y, base[2] + side[1] * (a - 1)];
    let mut cells = Vec::new();
    for y in 0..5 {
        for a in 0..4 {
            if y == 0 || y == 4 || a == 0 || a == 3 {
                cells.push(at(a, y));
            }
        }
    }
    (cells, at(1, 0))
}

/// A `size`×`size` square under `feet`, nearest first.
pub fn platform(feet: [i32; 3], size: i32) -> Vec<[i32; 3]> {
    let r = size / 2;
    let mut cells: Vec<[i32; 3]> = (-r..=size - 1 - r)
        .flat_map(|dx| (-r..=size - 1 - r).map(move |dz| [feet[0] + dx, feet[1] - 1, feet[2] + dz]))
        .collect();
    cells.sort_by_key(|c| (c[0] - feet[0]).abs() + (c[2] - feet[2]).abs());
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes() {
        assert_eq!(facing(0.0), [0, 1]);
        assert_eq!(facing(-90.0), [1, 0]);
        assert_eq!(facing(180.0), [0, -1]);
        let (frame, light) = portal([0, 64, 0], [0, 1]);
        assert_eq!(frame.len(), 14);
        assert!(frame.iter().all(|c| c[2] == 2));
        assert_eq!(light[1], 64);
        assert_eq!(platform([0, 64, 0], 3).len(), 9);
        assert_eq!(platform([0, 64, 0], 3)[0], [0, 63, 0]);
    }
}
