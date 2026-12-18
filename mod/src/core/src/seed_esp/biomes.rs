//! Biomes tab: biomes, biome-exclusive blocks/items (`found:`), and biome-exclusive mobs (`lives:`).

use super::structures::{END, NETHER, OVERWORLD, Placement, Structure, StructureKind, flat_distance};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

pub const BIOME_PREFIX: &str = "biome:";
pub const FOUND_PREFIX: &str = "found:";
pub const LIVES_PREFIX: &str = "lives:";
pub const PREFIXES: [&str; 3] = [BIOME_PREFIX, FOUND_PREFIX, LIVES_PREFIX];

pub const CAVES: [&str; 4] =
    ["minecraft:lush_caves", "minecraft:dripstone_caves", "minecraft:deep_dark", "minecraft:sulfur_caves"];
pub const SURFACE_HEIGHT: i32 = 256;
pub const CAVE_HEIGHTS: [i32; 5] = [48, 24, 0, -24, -48];
pub const STEP: i32 = 64;
pub const APART: f64 = 384.0;
const FAR: i32 = 12_000;
const NEAR: i32 = 6_000;
pub const BATCH: usize = 256;
pub const PER_JOB: usize = 8_192;

const fn color(key: &str) -> u32 {
    const PALETTE: [u32; 12] = [
        0xFFFF6B6B, 0xFFFFA94D, 0xFFFFD43B, 0xFFA9E34B, 0xFF51CF66, 0xFF38D9A9, 0xFF3BC9DB, 0xFF4DABF7, 0xFF748FFC,
        0xFFB197FC, 0xFFE599F7, 0xFFF783AC,
    ];
    let bytes = key.as_bytes();
    let (mut h, mut i) = (0x811C_9DC5u32, 0);
    while i < bytes.len() {
        h = (h ^ bytes[i] as u32).wrapping_mul(0x0100_0193);
        i += 1;
    }
    PALETTE[(h >> 8) as usize % PALETTE.len()]
}

const fn kind(
    key: &'static str,
    dimension: &'static str,
    names: &'static [&'static str],
    icon: &'static str,
    reach: i32,
) -> StructureKind {
    StructureKind {
        key,
        dimension,
        set: "biomes",
        placement: Placement::Biomes,
        names,
        icon,
        color: color(key),
        ship: false,
        reach,
        loot: None,
    }
}

const fn reach(dimension: &str) -> i32 {
    if dimension.len() == OVERWORLD.len() { FAR } else { NEAR }
}

macro_rules! biome {
    ($name:literal, $dim:expr, $icon:literal) => {
        kind(
            concat!("biome:minecraft:", $name),
            $dim,
            &[concat!("minecraft:", $name)],
            concat!("minecraft:", $icon),
            reach($dim),
        )
    };
}

macro_rules! found {
    ($name:literal, $dim:expr, [$($biome:literal),*]) => {
        kind(
            concat!("found:minecraft:", $name),
            $dim,
            &[$(concat!("minecraft:", $biome)),*],
            concat!("minecraft:", $name),
            reach($dim),
        )
    };
}

macro_rules! lives {
    ($name:literal, $dim:expr, [$($biome:literal),*]) => {
        kind(
            concat!("lives:minecraft:", $name),
            $dim,
            &[$(concat!("minecraft:", $biome)),*],
            concat!("minecraft:", $name, "_spawn_egg"),
            reach($dim),
        )
    };
}

pub const KINDS: &[StructureKind] = &[
    biome!("plains", OVERWORLD, "grass_block"),
    biome!("sunflower_plains", OVERWORLD, "sunflower"),
    biome!("meadow", OVERWORLD, "cornflower"),
    biome!("cherry_grove", OVERWORLD, "cherry_sapling"),
    biome!("forest", OVERWORLD, "oak_sapling"),
    biome!("flower_forest", OVERWORLD, "allium"),
    biome!("birch_forest", OVERWORLD, "birch_sapling"),
    biome!("old_growth_birch_forest", OVERWORLD, "birch_log"),
    biome!("dappled_forest", OVERWORLD, "poplar_sapling"),
    biome!("dark_forest", OVERWORLD, "dark_oak_sapling"),
    biome!("pale_garden", OVERWORLD, "pale_oak_sapling"),
    biome!("jungle", OVERWORLD, "jungle_sapling"),
    biome!("sparse_jungle", OVERWORLD, "melon"),
    biome!("bamboo_jungle", OVERWORLD, "bamboo"),
    biome!("taiga", OVERWORLD, "spruce_sapling"),
    biome!("old_growth_pine_taiga", OVERWORLD, "podzol"),
    biome!("old_growth_spruce_taiga", OVERWORLD, "mossy_cobblestone"),
    biome!("snowy_taiga", OVERWORLD, "spruce_leaves"),
    biome!("snowy_plains", OVERWORLD, "snow_block"),
    biome!("ice_spikes", OVERWORLD, "packed_ice"),
    biome!("grove", OVERWORLD, "powder_snow_bucket"),
    biome!("snowy_slopes", OVERWORLD, "snowball"),
    biome!("jagged_peaks", OVERWORLD, "goat_horn"),
    biome!("frozen_peaks", OVERWORLD, "ice"),
    biome!("stony_peaks", OVERWORLD, "calcite"),
    biome!("windswept_hills", OVERWORLD, "stone"),
    biome!("windswept_gravelly_hills", OVERWORLD, "gravel"),
    biome!("windswept_forest", OVERWORLD, "spruce_log"),
    biome!("savanna", OVERWORLD, "acacia_sapling"),
    biome!("savanna_plateau", OVERWORLD, "acacia_log"),
    biome!("windswept_savanna", OVERWORLD, "acacia_leaves"),
    biome!("desert", OVERWORLD, "sand"),
    biome!("badlands", OVERWORLD, "red_sand"),
    biome!("eroded_badlands", OVERWORLD, "terracotta"),
    biome!("wooded_badlands", OVERWORLD, "coarse_dirt"),
    biome!("swamp", OVERWORLD, "lily_pad"),
    biome!("mangrove_swamp", OVERWORLD, "mangrove_propagule"),
    biome!("mushroom_fields", OVERWORLD, "mycelium"),
    biome!("beach", OVERWORLD, "turtle_egg"),
    biome!("snowy_beach", OVERWORLD, "snow"),
    biome!("stony_shore", OVERWORLD, "andesite"),
    biome!("river", OVERWORLD, "water_bucket"),
    biome!("frozen_river", OVERWORLD, "salmon"),
    biome!("ocean", OVERWORLD, "cod"),
    biome!("deep_ocean", OVERWORLD, "prismarine"),
    biome!("warm_ocean", OVERWORLD, "brain_coral_block"),
    biome!("lukewarm_ocean", OVERWORLD, "tropical_fish"),
    biome!("deep_lukewarm_ocean", OVERWORLD, "pufferfish"),
    biome!("cold_ocean", OVERWORLD, "kelp"),
    biome!("deep_cold_ocean", OVERWORLD, "dried_kelp_block"),
    biome!("frozen_ocean", OVERWORLD, "blue_ice"),
    biome!("deep_frozen_ocean", OVERWORLD, "polar_bear_spawn_egg"),
    biome!("lush_caves", OVERWORLD, "flowering_azalea"),
    biome!("dripstone_caves", OVERWORLD, "pointed_dripstone"),
    biome!("sulfur_caves", OVERWORLD, "sulfur"),
    biome!("deep_dark", OVERWORLD, "sculk"),
    biome!("nether_wastes", NETHER, "netherrack"),
    biome!("crimson_forest", NETHER, "crimson_nylium"),
    biome!("warped_forest", NETHER, "warped_nylium"),
    biome!("soul_sand_valley", NETHER, "soul_sand"),
    biome!("basalt_deltas", NETHER, "basalt"),
    biome!("the_end", END, "end_stone"),
    biome!("end_highlands", END, "chorus_flower"),
    biome!("end_midlands", END, "chorus_plant"),
    biome!("end_barrens", END, "end_stone_bricks"),
    biome!("small_end_islands", END, "ender_pearl"),
    found!("bamboo", OVERWORLD, ["bamboo_jungle", "jungle"]),
    found!("cocoa_beans", OVERWORLD, ["jungle", "sparse_jungle"]),
    found!("melon", OVERWORLD, ["jungle", "bamboo_jungle", "sparse_jungle"]),
    found!("jungle_log", OVERWORLD, ["jungle", "bamboo_jungle", "sparse_jungle"]),
    found!("cherry_log", OVERWORLD, ["cherry_grove"]),
    found!("pink_petals", OVERWORLD, ["cherry_grove"]),
    found!("pale_oak_log", OVERWORLD, ["pale_garden"]),
    found!("pale_moss_block", OVERWORLD, ["pale_garden"]),
    found!("closed_eyeblossom", OVERWORLD, ["pale_garden"]),
    found!("resin_clump", OVERWORLD, ["pale_garden"]),
    found!("poplar_log", OVERWORLD, ["dappled_forest"]),
    found!("red_shrub", OVERWORLD, ["dappled_forest"]),
    found!("dark_oak_log", OVERWORLD, ["dark_forest"]),
    found!("red_mushroom_block", OVERWORLD, ["dark_forest", "mushroom_fields"]),
    found!("mangrove_log", OVERWORLD, ["mangrove_swamp"]),
    found!("mud", OVERWORLD, ["mangrove_swamp"]),
    found!("acacia_log", OVERWORLD, ["savanna", "savanna_plateau", "windswept_savanna"]),
    found!(
        "birch_log",
        OVERWORLD,
        ["birch_forest", "old_growth_birch_forest", "forest", "flower_forest", "dark_forest", "meadow"]
    ),
    found!(
        "spruce_log",
        OVERWORLD,
        [
            "taiga",
            "snowy_taiga",
            "old_growth_pine_taiga",
            "old_growth_spruce_taiga",
            "grove",
            "snowy_plains",
            "ice_spikes",
            "windswept_hills",
            "windswept_gravelly_hills",
            "windswept_forest"
        ]
    ),
    found!("sweet_berries", OVERWORLD, ["taiga", "snowy_taiga", "old_growth_pine_taiga", "old_growth_spruce_taiga"]),
    found!("podzol", OVERWORLD, ["old_growth_pine_taiga", "old_growth_spruce_taiga", "bamboo_jungle"]),
    found!("mossy_cobblestone", OVERWORLD, ["old_growth_pine_taiga", "old_growth_spruce_taiga"]),
    found!("mycelium", OVERWORLD, ["mushroom_fields"]),
    found!(
        "bee_nest",
        OVERWORLD,
        ["meadow", "plains", "sunflower_plains", "cherry_grove", "flower_forest", "mangrove_swamp"]
    ),
    found!("sunflower", OVERWORLD, ["sunflower_plains"]),
    found!(
        "rose_bush",
        OVERWORLD,
        ["flower_forest", "forest", "birch_forest", "old_growth_birch_forest", "dark_forest"]
    ),
    found!("lilac", OVERWORLD, ["flower_forest", "forest", "birch_forest", "old_growth_birch_forest", "dark_forest"]),
    found!("peony", OVERWORLD, ["flower_forest", "forest", "birch_forest", "old_growth_birch_forest", "dark_forest"]),
    found!(
        "lily_of_the_valley",
        OVERWORLD,
        ["flower_forest", "forest", "birch_forest", "old_growth_birch_forest", "dark_forest"]
    ),
    found!("allium", OVERWORLD, ["flower_forest", "meadow"]),
    found!("cornflower", OVERWORLD, ["plains", "sunflower_plains", "flower_forest", "meadow"]),
    found!("azure_bluet", OVERWORLD, ["plains", "sunflower_plains", "flower_forest", "meadow"]),
    found!("oxeye_daisy", OVERWORLD, ["plains", "sunflower_plains", "flower_forest", "meadow"]),
    found!("red_tulip", OVERWORLD, ["plains", "sunflower_plains", "flower_forest"]),
    found!("wildflowers", OVERWORLD, ["birch_forest", "old_growth_birch_forest", "meadow"]),
    found!("blue_orchid", OVERWORLD, ["swamp"]),
    found!("lily_pad", OVERWORLD, ["swamp", "mangrove_swamp"]),
    found!("cactus", OVERWORLD, ["desert", "badlands", "eroded_badlands", "wooded_badlands"]),
    found!(
        "dead_bush",
        OVERWORLD,
        [
            "desert",
            "badlands",
            "eroded_badlands",
            "wooded_badlands",
            "old_growth_pine_taiga",
            "old_growth_spruce_taiga",
            "swamp",
            "mangrove_swamp"
        ]
    ),
    found!("sand", OVERWORLD, ["desert"]),
    found!("red_sand", OVERWORLD, ["badlands", "eroded_badlands", "wooded_badlands"]),
    found!("terracotta", OVERWORLD, ["badlands", "eroded_badlands", "wooded_badlands"]),
    found!("powder_snow_bucket", OVERWORLD, ["grove", "snowy_slopes"]),
    found!("packed_ice", OVERWORLD, ["ice_spikes", "frozen_peaks", "frozen_ocean", "deep_frozen_ocean"]),
    found!("blue_ice", OVERWORLD, ["frozen_ocean", "deep_frozen_ocean"]),
    found!("calcite", OVERWORLD, ["stony_peaks"]),
    found!(
        "emerald_ore",
        OVERWORLD,
        [
            "windswept_hills",
            "windswept_gravelly_hills",
            "windswept_forest",
            "meadow",
            "cherry_grove",
            "grove",
            "snowy_slopes",
            "jagged_peaks",
            "frozen_peaks",
            "stony_peaks"
        ]
    ),
    found!("sea_pickle", OVERWORLD, ["warm_ocean"]),
    found!("brain_coral_block", OVERWORLD, ["warm_ocean"]),
    found!(
        "kelp",
        OVERWORLD,
        ["ocean", "deep_ocean", "cold_ocean", "deep_cold_ocean", "lukewarm_ocean", "deep_lukewarm_ocean"]
    ),
    found!("glow_berries", OVERWORLD, ["lush_caves"]),
    found!("flowering_azalea", OVERWORLD, ["lush_caves"]),
    found!("spore_blossom", OVERWORLD, ["lush_caves"]),
    found!("big_dripleaf", OVERWORLD, ["lush_caves"]),
    found!("moss_block", OVERWORLD, ["lush_caves"]),
    found!("pointed_dripstone", OVERWORLD, ["dripstone_caves"]),
    found!("sulfur", OVERWORLD, ["sulfur_caves"]),
    found!("sulfur_spike", OVERWORLD, ["sulfur_caves"]),
    found!("sculk_catalyst", OVERWORLD, ["deep_dark"]),
    found!("crimson_stem", NETHER, ["crimson_forest"]),
    found!("nether_wart_block", NETHER, ["crimson_forest"]),
    found!("weeping_vines", NETHER, ["crimson_forest"]),
    found!("warped_stem", NETHER, ["warped_forest"]),
    found!("warped_wart_block", NETHER, ["warped_forest"]),
    found!("twisting_vines", NETHER, ["warped_forest"]),
    found!("shroomlight", NETHER, ["crimson_forest", "warped_forest"]),
    found!("soul_sand", NETHER, ["soul_sand_valley"]),
    found!("bone_block", NETHER, ["soul_sand_valley"]),
    found!("basalt", NETHER, ["basalt_deltas", "soul_sand_valley"]),
    found!("chorus_fruit", END, ["end_highlands"]),
    lives!("panda", OVERWORLD, ["bamboo_jungle", "jungle"]),
    lives!("parrot", OVERWORLD, ["bamboo_jungle", "jungle"]),
    lives!("ocelot", OVERWORLD, ["bamboo_jungle", "jungle"]),
    lives!("axolotl", OVERWORLD, ["lush_caves"]),
    lives!("frog", OVERWORLD, ["swamp", "mangrove_swamp"]),
    lives!("mooshroom", OVERWORLD, ["mushroom_fields"]),
    lives!("polar_bear", OVERWORLD, ["snowy_plains", "ice_spikes", "frozen_ocean", "deep_frozen_ocean"]),
    lives!("goat", OVERWORLD, ["snowy_slopes", "jagged_peaks", "frozen_peaks"]),
    lives!("turtle", OVERWORLD, ["beach"]),
    lives!("camel", OVERWORLD, ["desert"]),
    lives!(
        "armadillo",
        OVERWORLD,
        ["savanna", "savanna_plateau", "windswept_savanna", "badlands", "eroded_badlands", "wooded_badlands"]
    ),
    lives!(
        "fox",
        OVERWORLD,
        ["taiga", "snowy_taiga", "old_growth_pine_taiga", "old_growth_spruce_taiga", "grove", "dappled_forest"]
    ),
    lives!(
        "wolf",
        OVERWORLD,
        [
            "forest",
            "taiga",
            "snowy_taiga",
            "old_growth_pine_taiga",
            "old_growth_spruce_taiga",
            "grove",
            "sparse_jungle",
            "savanna_plateau",
            "wooded_badlands"
        ]
    ),
    lives!("llama", OVERWORLD, ["savanna_plateau", "windswept_hills", "windswept_gravelly_hills", "windswept_forest"]),
    lives!("horse", OVERWORLD, ["plains", "sunflower_plains", "savanna", "savanna_plateau", "windswept_savanna"]),
    lives!(
        "donkey",
        OVERWORLD,
        ["plains", "sunflower_plains", "savanna", "savanna_plateau", "windswept_savanna", "meadow"]
    ),
    lives!("dolphin", OVERWORLD, ["ocean", "deep_ocean", "lukewarm_ocean", "deep_lukewarm_ocean", "warm_ocean"]),
    lives!("pufferfish", OVERWORLD, ["lukewarm_ocean", "deep_lukewarm_ocean", "warm_ocean"]),
    lives!("creaking", OVERWORLD, ["pale_garden"]),
    lives!("sulfur_cube", OVERWORLD, ["sulfur_caves"]),
    lives!("bogged", OVERWORLD, ["swamp", "mangrove_swamp"]),
    lives!("husk", OVERWORLD, ["desert"]),
    lives!("parched", OVERWORLD, ["desert"]),
    lives!("stray", OVERWORLD, ["snowy_plains", "ice_spikes"]),
    lives!("hoglin", NETHER, ["crimson_forest"]),
    lives!("piglin", NETHER, ["crimson_forest", "nether_wastes"]),
    lives!("magma_cube", NETHER, ["basalt_deltas", "nether_wastes"]),
    lives!("ghast", NETHER, ["soul_sand_valley", "basalt_deltas", "nether_wastes"]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Biome(&'static str),
    Found(&'static str),
    Lives(&'static str),
}

pub fn sort(kind: &StructureKind) -> Option<Sort> {
    let key = kind.key;
    key.strip_prefix(BIOME_PREFIX)
        .map(Sort::Biome)
        .or_else(|| key.strip_prefix(FOUND_PREFIX).map(Sort::Found))
        .or_else(|| key.strip_prefix(LIVES_PREFIX).map(Sort::Lives))
}

pub fn underground(kind: &StructureKind) -> bool {
    kind.placement == Placement::Biomes && kind.names.iter().any(|n| CAVES.contains(n))
}

fn on_surface(kind: &StructureKind) -> bool {
    kind.names.iter().any(|n| !CAVES.contains(n))
}

type Caves = Box<[(u16, i32)]>;

#[derive(Default)]
pub struct Grid {
    seed: i64,
    dimension: &'static str,
    names: Vec<String>,
    surface: HashMap<[i32; 2], u16>,
    caves: HashMap<[i32; 2], Caves>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Search {
    pub places: BTreeMap<usize, Vec<Structure>>,
    pub done: bool,
}

fn offsets() -> &'static [[i32; 2]] {
    static OFFSETS: OnceLock<Vec<[i32; 2]>> = OnceLock::new();
    OFFSETS.get_or_init(|| {
        let r = FAR / STEP;
        let mut out: Vec<[i32; 2]> = (-r..=r)
            .flat_map(|x| (-r..=r).map(move |z| [x, z]))
            .filter(|o| o[0] * o[0] + o[1] * o[1] <= r * r)
            .collect();
        out.sort_by_key(|o| o[0] * o[0] + o[1] * o[1]);
        out
    })
}

pub fn cell_of(at: [f64; 2]) -> [i32; 2] {
    at.map(|v| (v.floor() as i32).div_euclid(STEP))
}

fn middle(cell: [i32; 2]) -> [i32; 2] {
    cell.map(|c| c * STEP + STEP / 2)
}

impl Grid {
    pub fn of(&mut self, seed: i64, dimension: &'static str) {
        if self.seed != seed || self.dimension != dimension {
            *self = Self { seed, dimension, ..Self::default() };
        }
    }

    fn index(&mut self, name: &str) -> u16 {
        let i = self.names.iter().position(|n| n == name).unwrap_or_else(|| {
            self.names.push(name.to_owned());
            self.names.len() - 1
        });
        i as u16
    }

    pub fn search(
        &mut self,
        table: &[StructureKind],
        kinds: &[usize],
        at: [f64; 2],
        count: usize,
        limit: usize,
        mut ask: impl FnMut(&[[i32; 3]]) -> Vec<Option<String>>,
    ) -> Search {
        let from = cell_of(at);
        let mut places: BTreeMap<usize, Vec<Structure>> = kinds.iter().map(|&k| (k, Vec::new())).collect();
        let mut asked = 0;
        for ring in offsets().chunks(BATCH) {
            let blocks = f64::from(ring[0][0].pow(2) + ring[0][1].pow(2)).sqrt() * f64::from(STEP);
            let active: Vec<usize> = kinds
                .iter()
                .copied()
                .filter(|k| places[k].len() < count && blocks <= f64::from(table[*k].reach))
                .collect();
            if active.is_empty() {
                return Search { places, done: true };
            }
            if asked >= limit {
                return Search { places, done: false };
            }
            let cells: Vec<[i32; 2]> = ring.iter().map(|o| [from[0] + o[0], from[1] + o[1]]).collect();
            if active.iter().any(|&k| on_surface(&table[k])) {
                asked += self.ask_surface(&cells, &mut ask);
            }
            if self.dimension == OVERWORLD && active.iter().any(|&k| underground(&table[k])) {
                asked += self.ask_caves(&cells, &mut ask);
            }
            for &k in &active {
                let kind = &table[k];
                let ids: Vec<bool> = self.names.iter().map(|n| kind.names.contains(&n.as_str())).collect();
                let is = |i: u16| ids.get(usize::from(i)).copied().unwrap_or(false);
                let out = places.get_mut(&k).expect("inserted above");
                for cell in &cells {
                    if out.len() >= count {
                        break;
                    }
                    let hit = on_surface(kind)
                        .then(|| self.surface.get(cell).filter(|i| is(**i)).map(|i| (*i, 80)))
                        .flatten()
                        .or_else(|| {
                            let caves = underground(kind).then(|| self.caves.get(cell)).flatten()?;
                            caves.iter().find(|(i, _)| is(*i)).copied()
                        });
                    let Some((i, y)) = hit else {
                        continue;
                    };
                    let [x, z] = middle(*cell);
                    let spot = [x, y, z];
                    let here = Structure {
                        set: kind.set,
                        name: self.names[usize::from(i)].clone(),
                        chunk: [x >> 4, z >> 4],
                        min: spot,
                        max: spot,
                        ..Structure::default()
                    };
                    if out.iter().all(|p| flat_distance(kind.at(p), kind.at(&here)) >= APART) {
                        out.push(here);
                    }
                }
            }
        }
        Search { places, done: true }
    }

    fn ask_surface(&mut self, cells: &[[i32; 2]], ask: &mut impl FnMut(&[[i32; 3]]) -> Vec<Option<String>>) -> usize {
        let new: Vec<[i32; 2]> = cells.iter().copied().filter(|c| !self.surface.contains_key(c)).collect();
        if new.is_empty() {
            return 0;
        }
        let y = if self.dimension == OVERWORLD { SURFACE_HEIGHT } else { 64 };
        let quarts: Vec<[i32; 3]> = new.iter().map(|c| middle(*c)).map(|[x, z]| [x >> 2, y >> 2, z >> 2]).collect();
        for (cell, name) in new.iter().zip(ask(&quarts)) {
            let i = self.index(name.as_deref().unwrap_or(""));
            self.surface.insert(*cell, i);
        }
        new.len()
    }

    fn ask_caves(&mut self, cells: &[[i32; 2]], ask: &mut impl FnMut(&[[i32; 3]]) -> Vec<Option<String>>) -> usize {
        let new: Vec<[i32; 2]> = cells.iter().copied().filter(|c| !self.caves.contains_key(c)).collect();
        if new.is_empty() {
            return 0;
        }
        let quarts: Vec<[i32; 3]> =
            new.iter().map(|c| middle(*c)).flat_map(|[x, z]| CAVE_HEIGHTS.map(|y| [x >> 2, y >> 2, z >> 2])).collect();
        let names = ask(&quarts);
        for (cell, names) in new.iter().zip(names.chunks(CAVE_HEIGHTS.len())) {
            let mut here: Vec<(u16, i32)> = Vec::new();
            for (name, y) in names.iter().zip(CAVE_HEIGHTS) {
                let Some(name) = name.as_deref().filter(|n| CAVES.contains(n)) else {
                    continue;
                };
                let i = self.index(name);
                if here.iter().all(|(j, _)| *j != i) {
                    here.push((i, y));
                }
            }
            self.caves.insert(*cell, here.into());
        }
        new.len() * CAVE_HEIGHTS.len()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{STRUCTURES, Tab, normalize, structure_id, structure_kind};
    use super::*;

    fn kind(key: &str) -> usize {
        structure_kind(key).unwrap_or_else(|| panic!("{key}"))
    }

    fn world(quarts: &[[i32; 3]]) -> Vec<Option<String>> {
        let name = |[x, y, z]: [i32; 3]| {
            let (x, y, z) = (x << 2, y << 2, z << 2);
            if y < 0 && x < -500 {
                "minecraft:lush_caves"
            } else if x > 1000 && z.abs() < 200 {
                "minecraft:bamboo_jungle"
            } else if (x + 9000).abs() < 100 && z.abs() < 100 {
                "minecraft:mushroom_fields"
            } else {
                "minecraft:plains"
            }
        };
        quarts.iter().map(|q| Some(name(*q).to_owned())).collect()
    }

    #[test]
    fn kinds_are_stored_by_their_own_keys() {
        let k = kind("found:minecraft:bamboo");
        assert_eq!(structure_id(k), "found:minecraft:bamboo");
        assert_eq!(normalize("found:minecraft:bamboo").as_deref(), Some("found:minecraft:bamboo"));
        assert_eq!(normalize("biome:minecraft:nowhere"), None);
        assert_eq!(Tab::of("biome:minecraft:jungle"), Tab::Biomes);
        assert_eq!(sort(&STRUCTURES[k]), Some(Sort::Found("minecraft:bamboo")));
        assert_eq!(sort(&STRUCTURES[kind("structure:village")]), None);
        let keys: std::collections::BTreeSet<_> = STRUCTURES.iter().map(|k| k.key).collect();
        assert_eq!(keys.len(), STRUCTURES.len(), "no key twice");
        for k in KINDS {
            for n in k.names {
                let b = &STRUCTURES[kind(&format!("{BIOME_PREFIX}{n}"))];
                assert_eq!(b.dimension, k.dimension, "{} in {n}", k.key);
            }
        }
    }

    #[test]
    fn the_nearest_places_are_found_and_merged() {
        let mut grid = Grid::default();
        grid.of(5, OVERWORLD);
        let (bamboo, mushrooms, lush) = (
            kind("found:minecraft:bamboo"),
            kind("biome:minecraft:mushroom_fields"),
            kind("biome:minecraft:lush_caves"),
        );
        let s = grid.search(&STRUCTURES, &[bamboo, lush], [0.0; 2], 2, usize::MAX, world);
        assert!(s.done);
        let near = &s.places[&bamboo];
        assert_eq!((near.len(), near[0].name.as_str()), (2, "minecraft:bamboo_jungle"));
        let k = &STRUCTURES[bamboo];
        assert!(near[0].min[0] > 1000 && near[0].min[0] < 1000 + 2 * STEP);
        assert!(flat_distance(k.at(&near[0]), k.at(&near[1])) >= APART);
        assert!(s.places[&lush][0].max[0] < -500 && s.places[&lush][0].min[1] < 0);
        let again = grid.search(&STRUCTURES, &[bamboo, lush], [0.0; 2], 2, usize::MAX, |_| panic!("cached"));
        assert_eq!(again, s);
        let mut jobs = 0;
        let s = loop {
            jobs += 1;
            let s = grid.search(&STRUCTURES, &[mushrooms], [0.0; 2], 1, 1024, world);
            if s.done {
                break s;
            }
        };
        assert!(jobs > 2 && (s.places[&mushrooms][0].min[0] + 9000).abs() < 100);
        grid.of(6, OVERWORLD);
        assert!(grid.surface.is_empty());
    }

    #[test]
    fn a_search_ends_at_its_reach() {
        let mut grid = Grid::default();
        grid.of(5, NETHER);
        let k = kind("biome:minecraft:basalt_deltas");
        let s = grid.search(&STRUCTURES, &[k], [0.0; 2], 1, usize::MAX, |q| {
            vec![Some("minecraft:nether_wastes".into()); q.len()]
        });
        assert!(s.done && s.places[&k].is_empty());
        assert!(grid.surface.len() < 4 * (NEAR / STEP).pow(2) as usize);
    }
}
