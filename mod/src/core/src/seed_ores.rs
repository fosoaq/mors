//! Ores the world seed predicts, for X-Ray's "by seed" and Infinity Miner: also those the client
//! doesn't see, on a server that hides ores (anti-xray) or beyond the loaded chunks.

use std::collections::BTreeSet;

use crate::seed_esp::blocks::SeedBlocks;

/// What X-Ray looks for by seed unless told otherwise: the ores worth a box of their own.
pub const DEFAULT_ORES: &[&str] =
    &["ancient_debris", "diamond_ore", "deepslate_diamond_ore", "emerald_ore", "deepslate_emerald_ore"];

/// Chunks around the player predicted for Infinity Miner.
pub const MINER_RANGE: i32 = 6;
/// Chunks around the player that must be predicted before the miner sets off.
pub const NEAR: i32 = 2;
/// The most places the miner hands to Baritone at once.
pub const HINTS: usize = 64;
/// The most boxes X-Ray draws.
pub const DRAWN: usize = 256;

/// A prediction cache with room for every ore of the chosen blocks.
pub fn cache() -> SeedBlocks {
    SeedBlocks { per_chunk: 128, total: 8192, ..SeedBlocks::default() }
}

/// The rock ores are generated in, which a server that hides ores shows in their place.
const HOST_ROCKS: &[&str] = &[
    "netherrack",
    "basalt",
    "smooth_basalt",
    "blackstone",
    "soul_sand",
    "soul_soil",
    "stone",
    "deepslate",
    "tuff",
    "granite",
    "diorite",
    "andesite",
    "end_stone",
];

/// Whether a predicted block may still be where the client sees `seen` (both block ids): the block
/// itself, or rock that may hide it. Air, a fluid or anything built means it is not there.
pub fn may_be_there(predicted: &str, seen: &str) -> bool {
    predicted == seen || HOST_ROCKS.contains(&seen.strip_prefix("minecraft:").unwrap_or(seen))
}

/// The block ids of the lists as the predictor takes them: full, sorted, once each.
pub fn targets<'a>(lists: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let set: BTreeSet<String> =
        lists.into_iter().filter(|b| !b.trim().is_empty()).map(|b| crate::modules::xray::full_id(b)).collect();
    set.into_iter().collect()
}

/// Whether every chunk within [`NEAR`] of `center` has been predicted.
pub fn near_done(cache: &SeedBlocks, center: [i32; 2]) -> bool {
    (-NEAR..=NEAR).all(|dx| (-NEAR..=NEAR).all(|dz| cache.asked.contains(&[center[0] + dx, center[1] + dz])))
}

/// X-Ray's box colour (ARGB) for a predicted block.
pub fn color(id: &str) -> u32 {
    let name = id.strip_prefix("minecraft:").unwrap_or(id);
    match name.strip_prefix("deepslate_").unwrap_or(name) {
        "ancient_debris" => 0xFFFF_7A1A,
        "diamond_ore" => 0xFF3C_E8F0,
        "emerald_ore" => 0xFF35_E060,
        "gold_ore" | "nether_gold_ore" => 0xFFFF_D83A,
        "iron_ore" => 0xFFE0_B090,
        "redstone_ore" => 0xFFFF_3B30,
        "lapis_ore" => 0xFF3D_6BFF,
        "copper_ore" => 0xFFE8_7A4A,
        _ => 0xFFE8_E8F0,
    }
}

/// Baritone's command that hands it the places, without the slash; no places clears them.
pub fn hint_command(places: &[[i32; 3]]) -> String {
    let mut line = String::from("b hint");
    for [x, y, z] in places {
        line.push_str(&format!(" {x} {y} {z}"));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rock_may_hide_an_ore_and_anything_else_may_not() {
        let debris = "minecraft:ancient_debris";
        assert!(may_be_there(debris, debris));
        assert!(may_be_there(debris, "minecraft:netherrack"));
        assert!(!may_be_there(debris, "minecraft:air"));
        assert!(!may_be_there(debris, "minecraft:lava"));
        assert!(!may_be_there(debris, "minecraft:chest"));
    }

    #[test]
    fn targets_are_full_ids_once_each() {
        let l: Vec<String> = ["diamond_ore", " ", "minecraft:Diamond_Ore", "ancient_debris"].map(String::from).into();
        assert_eq!(targets(&l), ["minecraft:ancient_debris", "minecraft:diamond_ore"]);
    }

    #[test]
    fn the_near_chunks_are_done_only_when_all_are() {
        let mut c = cache();
        for dx in -NEAR..=NEAR {
            for dz in -NEAR..=NEAR {
                assert!(!near_done(&c, [10, -3]));
                c.put_chunk([10 + dx, -3 + dz], Vec::new());
            }
        }
        assert!(near_done(&c, [10, -3]));
        assert!(!near_done(&c, [11, -3]));
    }

    #[test]
    fn the_hint_line_lists_the_places() {
        assert_eq!(hint_command(&[[1, 15, -2], [-30, 9, 4]]), "b hint 1 15 -2 -30 9 4");
        assert_eq!(hint_command(&[]), "b hint");
    }
}
