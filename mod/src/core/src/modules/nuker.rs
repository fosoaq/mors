//! Nuker: breaks the blocks around the player (shape sphere, cube or floor, mode all / flatten /
//! smash, legit or instant, range, walls range, delay, max blocks per tick, sort, list mode with a
//! whitelist or blacklist, swing, only suitable tools, ignore open inventory). A slow block is dug
//! over ticks like the player's own dig (the server times it); instantly breaking blocks go
//! several a tick.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "nuker";
pub const SHAPES: &[&str] = &["sphere", "cube"];
pub const MODES: &[&str] = &["all", "flatten", "smash"];
pub const SORTS: &[&str] = &["closest", "furthest", "top", "bottom"];
pub const LISTS: &[&str] = &["off", "whitelist", "blacklist"];

pub fn info() -> Info {
    Info::new(ID, "Nuker", Category::World, "Breaks the blocks around you.")
        .setting(
            Setting::choice("mode", "Mode", MODES, "all")
                .help("Flatten: only at your feet and above. Smash: only blocks that break at once."),
        )
        .setting(Setting::choice("shape", "Shape", SHAPES, "sphere"))
        .setting(
            Setting::float("range", "Range", 4.5, 1.0, 6.0, 0.5)
                .unit("blocks")
                .help("Servers allow about 4.5 (5 in creative)."),
        )
        .setting(Setting::int("up", "Up", 4, 0, 6).help("Blocks above the feet at most."))
        .setting(Setting::int("down", "Down", 3, 0, 6).help("Blocks below the feet at most."))
        .setting(Setting::bool("walls", "Through walls", true).help("Off: only blocks the eye sees."))
        .setting(Setting::int("delay", "Delay", 0, 0, 20).unit("ticks").help("Between blocks."))
        .setting(Setting::int("per_tick", "Max per tick", 4, 1, 16).help("Blocks that break at once, a tick."))
        .setting(Setting::choice("sort", "Sort", SORTS, "closest"))
        .setting(Setting::choice("list", "List mode", LISTS, "off"))
        .setting(
            Setting::list("blocks", "Blocks", &[])
                .of(crate::setting::Ids::Blocks)
                .help("Block ids for the white- or blacklist (minecraft:stone…)."),
        )
        .setting(Setting::bool("swing", "Swing", true))
        .setting(
            Setting::bool("only_tool", "Only suitable tools", false)
                .help("Skips blocks the held tool doesn't dig faster."),
        )
        .setting(
            Setting::bool("ignore_inventory", "Pause in screens", true)
                .help("Breaks nothing while an inventory or menu is open."),
        )
}

/// The options `around` takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub cube: bool,
    pub range: f64,
    pub up: i32,
    pub down: i32,
    pub flatten: bool,
}

/// The block positions in the area, around `feet` (the block the player stands in) and measured
/// from `eye`: nearest the eye first.
pub fn around(a: &Area, feet: [i32; 3], eye: [f64; 3]) -> Vec<([i32; 3], f64)> {
    let r = a.range.ceil() as i32;
    let low = if a.flatten { 0 } else { -a.down };
    let mut out = Vec::new();
    for dy in low..=a.up {
        for dx in -r..=r {
            for dz in -r..=r {
                let p = [feet[0] + dx, feet[1] + dy, feet[2] + dz];
                let d = distance(eye, p);
                let inside = if a.cube {
                    (f64::from(dx).abs() <= a.range) && (f64::from(dz).abs() <= a.range) && d <= a.range + 1.0
                } else {
                    d <= a.range
                };
                if inside {
                    out.push((p, d));
                }
            }
        }
    }
    out.sort_by(|x, y| x.1.total_cmp(&y.1));
    out
}

/// From the eye to the block's centre.
pub fn distance(eye: [f64; 3], p: [i32; 3]) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|i| f64::from(p[i]) + 0.5 - eye[i]);
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// The candidates in `sort` order (they come nearest first).
pub fn sort(list: &mut [([i32; 3], f64)], sort: &str) {
    match sort {
        "furthest" => list.sort_by(|a, b| b.1.total_cmp(&a.1)),
        "top" => list.sort_by(|a, b| b.0[1].cmp(&a.0[1]).then(a.1.total_cmp(&b.1))),
        "bottom" => list.sort_by(|a, b| a.0[1].cmp(&b.0[1]).then(a.1.total_cmp(&b.1))),
        _ => {}
    }
}

/// Whether the list mode lets `block` be broken.
pub fn listed(mode: &str, blocks: &[String], block: &str) -> bool {
    let short = block.strip_prefix("minecraft:").unwrap_or(block);
    let named = blocks.iter().any(|b| {
        let b = b.trim();
        b == block || b.strip_prefix("minecraft:").unwrap_or(b) == short
    });
    match mode {
        "whitelist" => named,
        "blacklist" => !named,
        _ => true,
    }
}

/// Blocks never worth a packet: fluids and the unbreakable ones the hardness doesn't say.
pub fn skipped(block: &str) -> bool {
    matches!(
        block,
        "minecraft:water"
            | "minecraft:lava"
            | "minecraft:bubble_column"
            | "minecraft:light"
            | "minecraft:barrier"
            | "minecraft:structure_void"
            | "minecraft:moving_piston"
    )
}

/// A dig under way: the block and how far along it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dig {
    pub pos: [i32; 3],
    pub done: f32,
}

/// What Nuker remembers between ticks.
#[derive(Default)]
pub struct State {
    pub dig: Option<Dig>,
    /// Ticks to wait before the next block.
    pub wait: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area() {
        let a = Area { cube: false, range: 2.0, up: 2, down: 1, flatten: false };
        let l = around(&a, [0, 64, 0], [0.5, 65.62, 0.5]);
        assert!(l.iter().all(|(p, d)| *d <= 2.0 && p[1] >= 63 && p[1] <= 66));
        assert_eq!(l[0].0, [0, 65, 0]);
        let f = around(&Area { flatten: true, ..a }, [0, 64, 0], [0.5, 65.62, 0.5]);
        assert!(f.iter().all(|(p, _)| p[1] >= 64));
        let c = around(&Area { cube: true, ..a }, [0, 64, 0], [0.5, 65.62, 0.5]);
        assert!(c.len() > l.len());
    }

    #[test]
    fn lists() {
        let b = vec!["stone".to_string()];
        assert!(listed("whitelist", &b, "minecraft:stone") && !listed("whitelist", &b, "minecraft:dirt"));
        assert!(!listed("blacklist", &b, "minecraft:stone") && listed("off", &b, "minecraft:stone"));
        let mut l = vec![([0, 1, 0], 1.0), ([0, 3, 0], 2.0), ([0, 2, 0], 3.0)];
        sort(&mut l, "top");
        assert_eq!(l[0].0[1], 3);
        sort(&mut l, "furthest");
        assert_eq!(l[0].1, 3.0);
    }
}
