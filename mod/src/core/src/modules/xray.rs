//! X-Ray: every block but the chosen ones disappears, so ores, storage and spawners show through
//! the terrain, in full light.
//!
//! Options: a whitelist, which fluids stay, a wide default list (ores, mineral blocks, storage,
//! work blocks, portals), its own Fullbright on by default. On Horizon the game's own table of
//! hidden block states does the hiding (the mesher leaves those states out), so a block is
//! either drawn or not: the other blocks' opacity and "exposed only" need a mesher hook in the
//! fork first.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "xray";

pub const FLUIDS: &[&str] = &["none", "water", "lava", "both"];

/// The default list: what is worth finding in survival.
pub const DEFAULT_BLOCKS: &[&str] = &[
    // Ores.
    "coal_ore",
    "deepslate_coal_ore",
    "copper_ore",
    "deepslate_copper_ore",
    "iron_ore",
    "deepslate_iron_ore",
    "gold_ore",
    "deepslate_gold_ore",
    "redstone_ore",
    "deepslate_redstone_ore",
    "lapis_ore",
    "deepslate_lapis_ore",
    "diamond_ore",
    "deepslate_diamond_ore",
    "emerald_ore",
    "deepslate_emerald_ore",
    "nether_gold_ore",
    "nether_quartz_ore",
    "ancient_debris",
    // Mineral and raw blocks (bases, buried treasure).
    "coal_block",
    "copper_block",
    "iron_block",
    "gold_block",
    "redstone_block",
    "lapis_block",
    "diamond_block",
    "emerald_block",
    "netherite_block",
    "raw_iron_block",
    "raw_copper_block",
    "raw_gold_block",
    // Storage.
    "chest",
    "trapped_chest",
    "barrel",
    "ender_chest",
    "shulker_box",
    "hopper",
    "dispenser",
    "dropper",
    // Spawners and structures.
    "spawner",
    "trial_spawner",
    "vault",
    "end_portal_frame",
    "end_portal",
    "nether_portal",
    // Work blocks that give a base away.
    "furnace",
    "blast_furnace",
    "smoker",
    "crafting_table",
    "enchanting_table",
    "anvil",
    "beacon",
    "respawn_anchor",
    "lodestone",
];

pub fn info() -> Info {
    Info::new(ID, "X-Ray", Category::Render, "Hides every block but the chosen ones, which show through the terrain.")
        .bind("x")
        .safe()
        .setting(
            Setting::list("blocks", "Blocks", DEFAULT_BLOCKS).of(crate::setting::Ids::Blocks)
                .help("Blocks that stay drawn (ids, `minecraft:` optional). `.set xray blocks +id` adds, `-id` takes out."),
        )
        .setting(Setting::choice("fluids", "Fluids shown", FLUIDS, "none").help("Which fluids stay drawn."))
        .setting(Setting::bool("fullbright", "Fullbright", true).help("Lights what is left, deep underground too."))
        .setting(Setting::bool("ghost", "Ghost terrain", false).help("The hidden terrain stays faintly drawn where it meets air or water, so caves and the surface stay readable."))
        .setting(Setting::choice("ghost_look", "Ghost look", &["blocks", "glass"], "blocks").shown_when("ghost", &["true"]).help("Blocks: their own textures, see-through. Glass: a clear glass shell in a colour."))
        .setting(Setting::int("ghost_opacity", "Ghost opacity", 25, 5, 100).unit("%").shown_when("ghost_look", &["blocks"]))
        .setting(Setting::color("ghost_color", "Ghost colour", 0xb4c8ffff).shown_when("ghost_look", &["glass"]))
        .setting(Setting::bool("exposed_only", "Exposed only", false).help("Shows a chosen block only where it touches air, water or another see-through block."))
        .setting(Setting::bool("by_seed", "Ores by seed", false).help("Boxes where the world seed puts ores, also those a server hides. Needs the seed (Seed Cracker)."))
        .setting(Setting::list("seed_blocks", "Seed ores", crate::seed_ores::DEFAULT_ORES).of(crate::setting::Ids::Blocks).shown_when("by_seed", &["true"]))
        .setting(Setting::int("seed_range", "Seed range", 6, 2, 12).unit("chunks").shown_when("by_seed", &["true"]))
}

/// `minecraft:` added to an id that has no namespace, lower case.
pub fn full_id(id: &str) -> String {
    let id = id.trim().to_ascii_lowercase();
    if id.contains(':') { id } else { format!("minecraft:{id}") }
}

/// What X-Ray shows: the chosen blocks (full ids) and the fluids kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub blocks: Vec<String>,
    pub water: bool,
    pub lava: bool,
}

impl View {
    pub fn new(blocks: &[String], fluids: &str) -> View {
        let mut blocks: Vec<String> = blocks.iter().map(|b| full_id(b)).collect();
        blocks.sort();
        blocks.dedup();
        View { blocks, water: matches!(fluids, "water" | "both"), lava: matches!(fluids, "lava" | "both") }
    }

    /// Whether a state of block `name` (a full id) stays drawn.
    pub fn shows(&self, name: &str) -> bool {
        match name {
            "minecraft:water" => self.water,
            "minecraft:lava" => self.lava,
            _ => self.blocks.binary_search_by(|b| b.as_str().cmp(name)).is_ok(),
        }
    }

    /// By block state id, from each state's block name: whether it is hidden. Air (state 0) is
    /// never drawn anyway and stays out of the table.
    pub fn hidden<'a>(&self, names: impl Iterator<Item = &'a str>) -> Vec<bool> {
        names.enumerate().map(|(i, n)| i != 0 && !self.shows(n)).collect()
    }
}

/// What X-Ray remembers: the view the game's table was last built from (none while off).
#[derive(Default)]
pub struct State {
    pub built: Option<View>,
    /// Whether the sections were meshed with exposed-only on.
    pub exposed: bool,
    /// The ghost terrain the sections were meshed with (`live::Ghost`), None while off.
    pub ghost: Option<crate::live::Ghost>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_completed_and_fluids_follow_the_choice() {
        let v = View::new(&["diamond_ore".into(), "Minecraft:Chest".into(), "diamond_ore".into()], "lava");
        assert_eq!(v.blocks, vec!["minecraft:chest", "minecraft:diamond_ore"]);
        assert!(v.shows("minecraft:diamond_ore") && v.shows("minecraft:lava"));
        assert!(!v.shows("minecraft:stone") && !v.shows("minecraft:water"));
    }

    #[test]
    fn the_table_hides_all_but_the_chosen_and_never_air() {
        let v = View::new(&["diamond_ore".into()], "none");
        let names = ["minecraft:air", "minecraft:stone", "minecraft:diamond_ore", "minecraft:water"];
        assert_eq!(v.hidden(names.into_iter()), vec![false, true, false, true]);
    }

    #[test]
    fn the_default_list_reads_as_block_ids() {
        for b in DEFAULT_BLOCKS {
            assert!(!b.contains(':') && b.chars().all(|c| c.is_ascii_lowercase() || c == '_'), "{b}");
        }
    }
}
