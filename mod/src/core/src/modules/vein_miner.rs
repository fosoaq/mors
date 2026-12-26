//! Vein Miner: breaking a block digs the connected blocks of its kind too (blocks list, depth /
//! max, range).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "vein_miner";

pub fn info() -> Info {
    Info::new(ID, "Vein Miner", Category::World, "Breaking a block also digs the connected blocks of its kind.")
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &["_ore", "_log", "minecraft:ancient_debris", "minecraft:glowstone", "minecraft:amethyst_cluster"],
            )
            .of(crate::setting::Ids::Blocks)
            .help("Block ids or endings (_ore, _log); empty: every block."),
        )
        .setting(Setting::int("max", "Max blocks", 32, 1, 128))
        .setting(Setting::float("range", "Range", 4.5, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(
            Setting::bool("diagonal", "Diagonals", true)
                .help("Blocks touching at an edge or corner count as connected."),
        )
}

/// Whether the list takes `block` (an entry is an id, or an ending such as `_ore`).
pub fn wanted(list: &[String], block: &str) -> bool {
    list.is_empty()
        || list.iter().map(|l| l.trim()).any(|l| {
            if l.starts_with('_') {
                block.ends_with(l)
            } else {
                block == l || block.strip_prefix("minecraft:") == Some(l)
            }
        })
}

/// The blocks connected to `start` for which `same` holds, nearest first, at most `max`
/// (`start` itself left out).
pub fn vein(start: [i32; 3], same: impl Fn([i32; 3]) -> bool, max: usize, diagonal: bool) -> Vec<[i32; 3]> {
    let mut seen = std::collections::HashSet::from([start]);
    let mut queue = std::collections::VecDeque::from([start]);
    let mut out = Vec::new();
    while let Some(p) = queue.pop_front() {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let n = (dx != 0) as i32 + (dy != 0) as i32 + (dz != 0) as i32;
                    if n == 0 || (!diagonal && n > 1) {
                        continue;
                    }
                    let q = [p[0] + dx, p[1] + dy, p[2] + dz];
                    if out.len() >= max || !seen.insert(q) || !same(q) {
                        continue;
                    }
                    out.push(q);
                    queue.push_back(q);
                }
            }
        }
    }
    out
}

/// What Vein Miner remembers: the block the player is digging, and the blocks queued.
#[derive(Default)]
pub struct State {
    pub digging: Option<([i32; 3], String)>,
    pub queue: Vec<[i32; 3]>,
    pub dig: Option<crate::modules::nuker::Dig>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn veins() {
        let ore = |p: [i32; 3]| p[1] == 0 && p[2] == 0 && (0..5).contains(&p[0]);
        assert_eq!(super::vein([0, 0, 0], ore, 10, false).len(), 4);
        assert_eq!(super::vein([0, 0, 0], ore, 2, false).len(), 2);
        assert!(super::wanted(&["_ore".into()], "minecraft:iron_ore"));
        assert!(!super::wanted(&["_ore".into()], "minecraft:stone"));
    }
}
