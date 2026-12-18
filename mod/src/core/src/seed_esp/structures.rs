//! Seed ESP & Hunt core state, structure/biome/loot matching, eye-of-ender triangulation,
//! foreseen spawner/feature prediction, and persisted configuration.

use super::biomes;
use super::blocks::{BlockScan, SeedBlocks};
use super::books::{BOOK_PREFIX, Books};
use super::sources::{BookSources, ItemSources};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard};

pub const PLAYER: &str = "minecraft:player";
pub const PLAYER_PREFIX: &str = "player:";
pub const BLOCK_PREFIX: &str = "block:";
pub const ITEM_PREFIX: &str = "item:";
pub const SPAWNER_PREFIX: &str = "spawner:";
pub const SPAWNER_BLOCKS: [&str; 2] = ["minecraft:spawner", "minecraft:trial_spawner"];
pub const SPAWNER_MOBS: [&str; 12] = [
    "minecraft:zombie",
    "minecraft:skeleton",
    "minecraft:spider",
    "minecraft:cave_spider",
    "minecraft:silverfish",
    "minecraft:blaze",
    "minecraft:magma_cube",
    "minecraft:husk",
    "minecraft:stray",
    "minecraft:bogged",
    "minecraft:slime",
    "minecraft:breeze",
];
pub const ALL_MOBS: &str = "mob:*";
pub const ALL_ITEMS: &str = "item:*";

pub const DEFAULT_SHOWN: &[&str] = &[
    PLAYER,
    "minecraft:blaze",
    "minecraft:bogged",
    "minecraft:breeze",
    "minecraft:cave_spider",
    "minecraft:creaking",
    "minecraft:creeper",
    "minecraft:drowned",
    "minecraft:elder_guardian",
    "minecraft:enderman",
    "minecraft:endermite",
    "minecraft:evoker",
    "minecraft:ghast",
    "minecraft:guardian",
    "minecraft:hoglin",
    "minecraft:husk",
    "minecraft:magma_cube",
    "minecraft:phantom",
    "minecraft:piglin",
    "minecraft:piglin_brute",
    "minecraft:pillager",
    "minecraft:ravager",
    "minecraft:shulker",
    "minecraft:silverfish",
    "minecraft:skeleton",
    "minecraft:slime",
    "minecraft:spider",
    "minecraft:stray",
    "minecraft:vex",
    "minecraft:vindicator",
    "minecraft:warden",
    "minecraft:witch",
    "minecraft:wither",
    "minecraft:wither_skeleton",
    "minecraft:zoglin",
    "minecraft:zombie",
    "minecraft:zombie_villager",
    "minecraft:zombified_piglin",
];

pub fn player_key(name: &str) -> String {
    format!("{PLAYER_PREFIX}{}", name.trim().to_lowercase())
}

pub fn normalize_id(id: &str) -> Option<String> {
    let id = id.trim().to_ascii_lowercase();
    let id = if id.contains(':') { id } else { format!("minecraft:{id}") };
    let (space, path) = id.split_once(':')?;
    let ok = |s: &str| {
        !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./".contains(c))
    };
    (ok(space) && ok(path)).then_some(id)
}

pub fn normalize(entry: &str) -> Option<String> {
    let entry = entry.trim();
    if entry == ALL_MOBS || entry == ALL_ITEMS {
        return Some(entry.to_owned());
    }
    if entry.starts_with(STRUCTURE_PREFIX) || is_biome_entry(entry) {
        return structure_kind(entry).map(structure_id);
    }
    if let Some(name) = entry.strip_prefix(PLAYER_PREFIX) {
        let ok = !name.is_empty() && name.len() <= 16 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        return ok.then(|| player_key(name));
    }
    for prefix in [BLOCK_PREFIX, ITEM_PREFIX, SPAWNER_PREFIX, BOOK_PREFIX] {
        if let Some(id) = entry.strip_prefix(prefix) {
            return normalize_id(id).map(|n| format!("{prefix}{n}"));
        }
    }
    normalize_id(entry)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chosen(pub BTreeSet<String>);

impl Chosen {
    pub fn read(line: &str) -> Self {
        Self(line.split(',').filter_map(normalize).collect())
    }

    pub fn line(&self) -> String {
        self.0.iter().cloned().collect::<Vec<_>>().join(",")
    }

    pub fn toggle(&mut self, entry: &str) -> bool {
        if self.0.remove(entry) {
            false
        } else {
            self.0.insert(entry.to_owned());
            true
        }
    }

    pub fn matches(&self, kind: &str, name: Option<&str>) -> bool {
        self.0.contains(kind)
            || (kind != PLAYER && self.0.contains(ALL_MOBS))
            || name.is_some_and(|n| self.0.contains(&player_key(n)))
    }

    pub fn has_item(&self, item: &str) -> bool {
        self.0.contains(ALL_ITEMS) || self.0.contains(&format!("{ITEM_PREFIX}{item}"))
    }

    pub fn blocks(&self) -> BTreeSet<&str> {
        let spawners = self.0.iter().any(|e| e.starts_with(SPAWNER_PREFIX));
        let blocks = self.0.iter().filter_map(|e| e.strip_prefix(BLOCK_PREFIX));
        blocks.chain(SPAWNER_BLOCKS.into_iter().filter(|_| spawners)).collect()
    }

    pub fn has_block(&self, block: &str, mob: Option<&str>) -> bool {
        self.0.contains(&format!("{BLOCK_PREFIX}{block}"))
            || (SPAWNER_BLOCKS.contains(&block)
                && mob.is_some_and(|m| self.0.contains(&format!("{SPAWNER_PREFIX}{m}"))))
    }

    pub fn books(&self) -> BTreeSet<&str> {
        self.0.iter().filter_map(|e| e.strip_prefix(BOOK_PREFIX)).collect()
    }

    pub fn items(&self) -> BTreeSet<&str> {
        self.0.iter().filter_map(|e| e.strip_prefix(ITEM_PREFIX)).collect()
    }

    pub fn clear(&mut self, tab: Tab) {
        self.0.retain(|e| Tab::of(e) != tab);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Box,
    Glow,
    Both,
}

impl Style {
    const ALL: [(Style, &'static str); 3] = [(Style::Box, "box"), (Style::Glow, "glow"), (Style::Both, "both")];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(s, _)| *s == self).map_or("both", |(_, n)| n)
    }

    pub fn read(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(s, _)| *s)
    }

    pub fn next(self) -> Self {
        match self {
            Style::Box => Style::Glow,
            Style::Glow => Style::Both,
            Style::Both => Style::Box,
        }
    }

    pub fn boxes(self) -> bool {
        self != Style::Glow
    }

    pub fn glows(self) -> bool {
        self != Style::Box
    }

    pub fn label(self, tab: Tab) -> &'static str {
        match (self, tab) {
            (Style::Box, _) => "Box",
            (Style::Glow, Tab::Blocks) => "Fill",
            (Style::Both, Tab::Blocks) => "Box + Fill",
            (Style::Glow, _) => "Glow",
            (Style::Both, _) => "Box + Glow",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub style: Style,
    pub tracers: bool,
    pub labels: bool,
}

pub const DEFAULT_LOOKS: [Look; 6] = [
    Look { style: Style::Both, tracers: false, labels: true },
    Look { style: Style::Both, tracers: false, labels: false },
    Look { style: Style::Both, tracers: false, labels: true },
    Look { style: Style::Box, tracers: false, labels: true },
    Look { style: Style::Both, tracers: true, labels: true },
    Look { style: Style::Box, tracers: false, labels: true },
];

pub const RANGE_MIN: i32 = 2;
pub const RANGE_MAX: i32 = 24;
pub const RANGES: [i32; 6] = [4, 8, 12, 16, 20, 24];
pub const DEFAULT_RANGE: i32 = 8;
pub const COUNTS: [usize; 6] = [1, 3, 5, 10, 20, 50];
pub const DEFAULT_COUNT: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub shown: Chosen,
    pub hunted: Chosen,
    pub looks: [Look; 6],
    pub range: i32,
    pub gear: bool,
    pub count: usize,
    pub blocks_by_seed: bool,
    pub item_sources: ItemSources,
    pub book_sources: BookSources,
    pub ships: BTreeMap<i64, BTreeMap<[i32; 2], Elytra>>,
    pub chests: BTreeMap<i64, BTreeMap<[i32; 3], Elytra>>,
    pub carts: BTreeMap<i64, BTreeSet<[i32; 3]>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shown: Chosen::default(),
            hunted: Chosen::default(),
            looks: DEFAULT_LOOKS,
            range: DEFAULT_RANGE,
            gear: true,
            count: DEFAULT_COUNT,
            blocks_by_seed: true,
            item_sources: ItemSources::all(),
            book_sources: BookSources::all(),
            ships: BTreeMap::new(),
            chests: BTreeMap::new(),
            carts: BTreeMap::new(),
        }
    }
}

const LINE_SHOWN: &str = "shown";
const LINE_HUNTED: &str = "hunted";
const LINE_RANGE: &str = "blockRange";
const LINE_GEAR: &str = "playerGear";
const LINE_COUNT: &str = "structureCount";
const LINE_LIBRARIANS: &str = "bookLibrarians";
const LINE_BLOCKS_BY_SEED: &str = "blocksBySeed";
const LINE_ITEM_SOURCES: &str = "itemSources";
const LINE_BOOK_SOURCES: &str = "bookSources";
const LINE_SHIPS: &str = "ships";
const LINE_CHESTS: &str = "chests";
const LINE_CARTS: &str = "carts";
const LOOK_LINES: [[&str; 3]; 6] = [
    ["style", "tracers", "labels"],
    ["styleBlocks", "tracersBlocks", "labelsBlocks"],
    ["styleItems", "tracersItems", "labelsItems"],
    ["styleStructures", "tracersStructures", "labelsStructures"],
    ["styleBooks", "tracersBooks", "labelsBooks"],
    ["styleBiomes", "tracersBiomes", "labelsBiomes"],
];

fn ships_world(line: &str) -> Option<i64> {
    line.strip_prefix(LINE_SHIPS)?.parse().ok()
}
fn chests_world(line: &str) -> Option<i64> {
    line.strip_prefix(LINE_CHESTS)?.parse().ok()
}
fn carts_world(line: &str) -> Option<i64> {
    line.strip_prefix(LINE_CARTS)?.parse().ok()
}
fn look_line(line: &str) -> Option<(usize, usize)> {
    LOOK_LINES.iter().enumerate().find_map(|(t, l)| l.iter().position(|n| *n == line).map(|part| (t, part)))
}

impl Settings {
    pub fn load(&mut self, line: &str, value: &str) {
        match line {
            LINE_SHOWN => self.shown = Chosen::read(value),
            LINE_HUNTED => self.hunted = Chosen::read(value),
            LINE_RANGE => {
                if let Ok(r) = value.parse::<i32>() {
                    self.range = r.clamp(RANGE_MIN, RANGE_MAX);
                }
            }
            LINE_GEAR => self.gear = value != "false",
            LINE_COUNT => {
                if let Ok(n) = value.parse::<usize>() {
                    self.count = n.clamp(1, 50);
                }
            }
            LINE_LIBRARIANS => {}
            LINE_BLOCKS_BY_SEED => self.blocks_by_seed = value != "false",
            LINE_ITEM_SOURCES => self.item_sources = ItemSources::read(value),
            LINE_BOOK_SOURCES => {
                self.book_sources = BookSources::read(value);
            }
            _ if ships_world(line).is_some() => {
                if let Some(world) = ships_world(line) {
                    self.ships.insert(world, ships_read(value));
                }
            }
            _ if chests_world(line).is_some() => {
                if let Some(world) = chests_world(line) {
                    self.chests.insert(world, chests_read(value));
                }
            }
            _ if carts_world(line).is_some() => {
                if let Some(world) = carts_world(line) {
                    self.carts.insert(world, chests_read(value).into_keys().collect());
                }
            }
            _ => {
                if let Some((t, part)) = look_line(line) {
                    let look = &mut self.looks[t];
                    match part {
                        0 => look.style = Style::read(value).unwrap_or(look.style),
                        1 => look.tracers = value == "true",
                        _ => look.labels = value == "true",
                    }
                }
            }
        }
    }

    pub fn serialize(&self) -> String {
        let mut lines = vec![
            "format=2".to_owned(),
            format!("{LINE_SHOWN}={}", self.shown.line()),
            format!("{LINE_HUNTED}={}", self.hunted.line()),
            format!("{LINE_RANGE}={}", self.range),
            format!("{LINE_GEAR}={}", self.gear),
            format!("{LINE_COUNT}={}", self.count),
            format!("{LINE_BLOCKS_BY_SEED}={}", self.blocks_by_seed),
            format!("{LINE_ITEM_SOURCES}={}", self.item_sources.line()),
            format!("{LINE_BOOK_SOURCES}={}", self.book_sources.line()),
        ];
        for (look, [style, tracers, labels]) in self.looks.iter().zip(LOOK_LINES) {
            lines.push(format!("{style}={}", look.style.name()));
            lines.push(format!("{tracers}={}", look.tracers));
            lines.push(format!("{labels}={}", look.labels));
        }
        for (w, s) in &self.ships {
            if !s.is_empty() {
                lines.push(format!("{LINE_SHIPS}{w}={}", ships_line(s)));
            }
        }
        for (w, c) in &self.chests {
            if !c.is_empty() {
                lines.push(format!("{LINE_CHESTS}{w}={}", chests_line(c)));
            }
        }
        for (w, carts) in &self.carts {
            if !carts.is_empty() {
                let map: BTreeMap<[i32; 3], Elytra> = carts.iter().map(|c| (*c, Elytra::Gone)).collect();
                lines.push(format!("{LINE_CARTS}{w}={}", chests_line(&map)));
            }
        }
        lines.join("\n") + "\n"
    }

    pub fn deserialize(text: &str) -> Self {
        let mut out = Self::default();
        let mut v2 = false;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let (k, v) = (k.trim(), v.trim());
                if k == "format" && v == "2" {
                    v2 = true;
                    continue;
                }
                out.load(k, v);
            }
        }
        // Migrate untouched v1 configs that saved the old pre-filled hostile-mob list.
        if !v2 && out.shown.0.len() == DEFAULT_SHOWN.len() && DEFAULT_SHOWN.iter().all(|id| out.shown.0.contains(*id)) {
            out.shown.0.clear();
        }
        out
    }

    pub fn next_count(&self) -> usize {
        COUNTS.iter().copied().find(|&c| c > self.count).unwrap_or(COUNTS[COUNTS.len() - 1])
    }

    pub fn prev_count(&self) -> usize {
        COUNTS.iter().copied().rev().find(|&c| c < self.count).unwrap_or(COUNTS[0])
    }

    pub fn look(&self, tab: Tab) -> Look {
        self.looks[tab.index()]
    }

    pub fn look_mut(&mut self, tab: Tab) -> &mut Look {
        &mut self.looks[tab.index()]
    }

    pub fn counts(&self, tab: Tab) -> bool {
        matches!(tab, Tab::Structures | Tab::Biomes | Tab::Books)
    }

    pub fn next_range(&self) -> i32 {
        RANGES.iter().copied().find(|&r| r > self.range).unwrap_or(RANGES[RANGES.len() - 1])
    }

    pub fn prev_range(&self) -> i32 {
        RANGES.iter().copied().rev().find(|&r| r < self.range).unwrap_or(RANGES[0])
    }
}

pub const MATERIALS: [&str; 7] = ["netherite", "diamond", "iron", "golden", "chainmail", "copper", "leather"];
const ARMOR_SLOTS: [&str; 4] = ["helmet", "chestplate", "leggings", "boots"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worn<'a> {
    Material(&'static str, u8),
    Item(&'a str),
}

pub fn material(id: &str) -> Option<&'static str> {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    let (prefix, slot) = id.rsplit_once('_')?;
    ARMOR_SLOTS.contains(&slot).then_some(())?;
    MATERIALS.iter().copied().find(|m| *m == prefix)
}

pub fn worn<'a>(pieces: &[Option<&'a str>]) -> Vec<Worn<'a>> {
    let mut out = Vec::new();
    for m in MATERIALS {
        let n = pieces.iter().flatten().filter(|id| material(id) == Some(m)).count();
        if n > 0 {
            out.push(Worn::Material(m, n as u8));
        }
    }
    out.extend(pieces.iter().flatten().filter(|id| material(id).is_none()).map(|id| Worn::Item(*id)));
    out
}

pub fn aimed(
    eye: [f64; 3],
    look: [f64; 3],
    targets: impl IntoIterator<Item = (i32, [f64; 3])>,
    cone: f64,
) -> Option<i32> {
    let cos = cone.to_radians().cos();
    targets
        .into_iter()
        .filter_map(|(id, at)| {
            let d: [f64; 3] = std::array::from_fn(|i| at[i] - eye[i]);
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let c = (d[0] * look[0] + d[1] * look[1] + d[2] * look[2]) / len.max(1e-9);
            (len > 0.5 && c >= cos).then_some((id, c))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

pub const HUNTED: u32 = 0xFFFFC020;

pub fn color(kind: &str, category: &str) -> u32 {
    if kind == PLAYER {
        return 0xFF5EA8FF;
    }
    match category {
        "monster" => 0xFFFF4040,
        "creature" | "ambient" | "axolotls" => 0xFF50E050,
        "water_creature" | "water_ambient" | "underground_water_creature" => 0xFF40E0D0,
        _ => 0xFFFFFFFF,
    }
}

pub fn thing_color(id: &str) -> u32 {
    const BY_NAME: &[(&str, u32)] = &[
        ("diamond", 0xFF4AEDD9),
        ("emerald", 0xFF17DD62),
        ("ancient_debris", 0xFFA0624A),
        ("netherite", 0xFFA0624A),
        ("gold", 0xFFFCDB3A),
        ("iron", 0xFFE0C0A8),
        ("copper", 0xFFE77C56),
        ("redstone", 0xFFFF2020),
        ("lapis", 0xFF3060FF),
        ("quartz", 0xFFF0EAE0),
        ("coal", 0xFF505050),
        ("amethyst", 0xFFB070F0),
        ("chest", 0xFFE0A040),
        ("barrel", 0xFFE0A040),
        ("shulker_box", 0xFFC080C0),
        ("spawner", 0xFFFF40FF),
        ("vault", 0xFFFF40FF),
        ("lava", 0xFFFF8000),
        ("water", 0xFF3070FF),
    ];
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    BY_NAME.iter().find(|(n, _)| path.contains(n)).map_or(0xFFD0A0FF, |(_, c)| *c)
}

pub fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt()
}

pub fn flat_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn block_center(b: [i32; 3]) -> [f64; 3] {
    b.map(|v| f64::from(v) + 0.5)
}

pub fn bearing(from: [f64; 3], yaw: f32, to: [f64; 3]) -> f32 {
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    let toward = (-dx).atan2(dz).to_degrees() as f32;
    (toward - yaw + 540.0).rem_euclid(360.0) - 180.0
}

pub fn look(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

pub const SHOW: u8 = 1;
pub const HUNT: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    Entity(u32),
    Block([i32; 3]),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub key: Key,
    pub label: String,
    pub at: [f64; 3],
    pub distance: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub targets: Vec<Target>,
    pub new: Option<Target>,
}

#[derive(Default)]
pub struct Hunt {
    known: BTreeSet<Key>,
}

impl Hunt {
    pub fn scan(&mut self, mut targets: Vec<Target>) -> Found {
        targets.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        let new = targets.iter().find(|t| !self.known.contains(&t.key)).cloned();
        self.known = targets.iter().map(|t| t.key).collect();
        Found { targets, new }
    }

    pub fn forget(&mut self) {
        self.known.clear();
    }
}

pub const SPAWNER_TILE: i32 = 8;
pub const SPAWNER_TILES: i32 = 4;
pub const SPAWNERS_FORESEEN: usize = 16;
pub const BREEZE: &str = "minecraft:breeze";

pub fn foreseen_mobs(dimension: &str) -> &'static [&'static str] {
    match dimension {
        OVERWORLD => &[
            "minecraft:zombie",
            "minecraft:skeleton",
            "minecraft:spider",
            "minecraft:cave_spider",
            "minecraft:silverfish",
            BREEZE,
        ],
        NETHER => &["minecraft:blaze", "minecraft:magma_cube"],
        _ => &[],
    }
}

pub fn foreseen_wants(hunted: &Chosen, dimension: &str) -> Vec<Option<&'static str>> {
    let mobs = foreseen_mobs(dimension);
    if mobs.is_empty() {
        return Vec::new();
    }
    if hunted.0.contains(&format!("{BLOCK_PREFIX}minecraft:spawner")) {
        return vec![None];
    }
    mobs.iter().filter(|m| hunted.0.contains(&format!("{SPAWNER_PREFIX}{m}"))).map(|&m| Some(m)).collect()
}

pub fn tile_of(x: f64, z: f64) -> [i32; 2] {
    let size = f64::from(SPAWNER_TILE * 16);
    [(x / size).floor() as i32, (z / size).floor() as i32]
}

fn tile_distance(at: [f64; 3], tile: [i32; 2]) -> f64 {
    let size = f64::from(SPAWNER_TILE * 16);
    let gap = |v: f64, t: i32| {
        let (lo, hi) = (f64::from(t) * size, f64::from(t + 1) * size);
        (lo - v).max(v - hi).max(0.0)
    };
    gap(at[0], tile[0]).hypot(gap(at[2], tile[1]))
}

#[derive(Default)]
pub struct Foreseen {
    pub seed: Option<i64>,
    pub dimension: &'static str,
    pub done: BTreeSet<[i32; 2]>,
    pub found: Vec<([i32; 3], String)>,
    pub features: Vec<Structure>,
    pub busy: bool,
    pub generation: u32,
}

impl Foreseen {
    pub fn reset(&mut self, seed: Option<i64>, dimension: &'static str) {
        *self = Foreseen { seed, dimension, generation: self.generation.wrapping_add(1), ..Foreseen::default() };
    }

    pub fn next(&self, at: [f64; 3], wants: &[Option<&str>], loot: impl Fn(f64) -> bool) -> Option<[i32; 2]> {
        let me = tile_of(at[0], at[2]);
        let r = SPAWNER_TILES;
        let tile = (-r..=r)
            .flat_map(|dx| (-r..=r).map(move |dz| [me[0] + dx, me[1] + dz]))
            .filter(|t| !self.done.contains(t))
            .min_by(|a, b| tile_distance(at, *a).total_cmp(&tile_distance(at, *b)))?;
        let left = tile_distance(at, tile);
        let known = |want: &Option<&str>| {
            self.found
                .iter()
                .filter(|(_, mob)| match want {
                    Some(w) => w == mob,
                    None => mob != BREEZE,
                })
                .any(|(p, _)| flat_distance(at, block_center(*p)) <= left)
        };
        let spawners = !wants.is_empty() && !wants.iter().all(known);
        (spawners || loot(left)).then_some(tile)
    }

    pub fn all_done(&self, at: [f64; 3]) -> bool {
        self.next(at, &[], |_| true).is_none()
    }

    pub fn add(&mut self, tile: [i32; 2], found: Vec<([i32; 3], String)>, features: Vec<Structure>) {
        self.done.insert(tile);
        for f in features {
            if !self.features.iter().any(|g| g.set == f.set && g.chunk == f.chunk) {
                self.features.push(f);
            }
        }
        for f in found {
            if !self.found.iter().any(|g| g.0 == f.0) {
                self.found.push(f);
            }
        }
    }

    pub fn nearest(&self, at: [f64; 3], wanted: impl Fn(&str) -> bool, n: usize) -> Vec<([i32; 3], String, f64)> {
        let mut out: Vec<([i32; 3], String, f64)> = self
            .found
            .iter()
            .filter(|(_, mob)| wanted(mob))
            .map(|(p, mob)| (*p, mob.clone(), distance(at, block_center(*p))))
            .collect();
        out.sort_by(|a, b| a.2.total_cmp(&b.2));
        out.truncate(n);
        out
    }
}

pub const STRUCTURE_PREFIX: &str = "structure:";

#[derive(Clone, Copy, Debug)]
pub struct JavaRandom(u64);

const MULTIPLIER: u64 = 0x5_DEEC_E66D;
const MASK: u64 = (1 << 48) - 1;

impl JavaRandom {
    pub fn new(seed: i64) -> Self {
        Self((seed as u64 ^ MULTIPLIER) & MASK)
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(MULTIPLIER).wrapping_add(0xB) & MASK;
        (self.0 >> (48 - bits)) as i32
    }

    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound & -bound == bound {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }

    pub fn next_long(&mut self) -> i64 {
        (i64::from(self.next(32)) << 32).wrapping_add(i64::from(self.next(32)))
    }

    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1 << 24) as f32
    }

    pub fn next_double(&mut self) -> f64 {
        let high = i64::from(self.next(26)) << 27;
        (high + i64::from(self.next(27))) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    pub fn large_feature(seed: i64, x: i32, z: i32) -> Self {
        let mut r = Self::new(seed);
        let (a, b) = (r.next_long(), r.next_long());
        Self::new(i64::from(x).wrapping_mul(a) ^ i64::from(z).wrapping_mul(b) ^ seed)
    }

    pub fn with_salt(seed: i64, x: i32, z: i32, salt: i32) -> Self {
        Self::new(
            i64::from(x)
                .wrapping_mul(341873128712)
                .wrapping_add(i64::from(z).wrapping_mul(132897987541))
                .wrapping_add(seed)
                .wrapping_add(i64::from(salt)),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    pub spacing: i32,
    pub separation: i32,
    pub salt: i32,
    pub triangular: bool,
}

impl Spread {
    pub fn start(self, seed: i64, sector: [i32; 2]) -> [i32; 2] {
        let mut r = JavaRandom::with_salt(seed, sector[0], sector[1], self.salt);
        let limit = self.spacing - self.separation;
        let mut spread =
            || if self.triangular { (r.next_int(limit) + r.next_int(limit)) / 2 } else { r.next_int(limit) };
        let sx = spread();
        let sz = spread();
        [sector[0] * self.spacing + sx, sector[1] * self.spacing + sz]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Spread(Spread),
    Mineshafts,
    Treasures,
    Rings,
    Biomes,
    Features,
}

impl Placement {
    pub fn may_start(self, seed: i64, c: [i32; 2]) -> bool {
        match self {
            Placement::Mineshafts => JavaRandom::large_feature(seed, c[0], c[1]).next_double() < f64::from(0.004f32),
            Placement::Treasures => JavaRandom::with_salt(seed, c[0], c[1], 10_387_320).next_float() < 0.01,
            Placement::Spread(_) | Placement::Rings | Placement::Biomes => true,
            Placement::Features => false,
        }
    }
}

const fn spread(spacing: i32, separation: i32, salt: i32, triangular: bool) -> Placement {
    Placement::Spread(Spread { spacing, separation, salt, triangular })
}

pub const OVERWORLD: &str = "minecraft:overworld";
pub const NETHER: &str = "minecraft:the_nether";
pub const END: &str = "minecraft:the_end";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StructureKind {
    pub key: &'static str,
    pub dimension: &'static str,
    pub set: &'static str,
    pub placement: Placement,
    pub names: &'static [&'static str],
    pub icon: &'static str,
    pub color: u32,
    pub ship: bool,
    pub reach: i32,
    pub loot: Option<Loot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loot {
    Item(&'static str),
    Book(&'static str),
    Books(Rolls),
    Items(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rolls {
    pub random: bool,
    pub only: &'static [&'static str],
}

impl Rolls {
    pub fn rolls(&self, enchantment: &str) -> bool {
        (self.random && on_random_loot(enchantment)) || self.only.contains(&enchantment)
    }
}

impl Loot {
    pub fn is(&self, item: &str, enchantments: &[&str]) -> bool {
        match self {
            Loot::Item(i) => *i == item,
            Loot::Book(e) => item == ENCHANTED_BOOK && enchantments.contains(e),
            Loot::Books(_) | Loot::Items(_) => false,
        }
    }
}

pub const ENCHANTED_BOOK: &str = "minecraft:enchanted_book";
pub const SWIFT_SNEAK: &str = "minecraft:swift_sneak";
pub const SOUL_SPEED: &str = "minecraft:soul_speed";
pub const NETHERITE_UPGRADE: &str = "minecraft:netherite_upgrade_smithing_template";
pub const CHEST_ONLY_BOOKS: [&str; 2] = [SWIFT_SNEAK, SOUL_SPEED];

pub const ENCHANTMENTS: [&str; 43] = [
    "minecraft:protection",
    "minecraft:fire_protection",
    "minecraft:feather_falling",
    "minecraft:blast_protection",
    "minecraft:projectile_protection",
    "minecraft:respiration",
    "minecraft:aqua_affinity",
    "minecraft:thorns",
    "minecraft:depth_strider",
    "minecraft:sharpness",
    "minecraft:smite",
    "minecraft:bane_of_arthropods",
    "minecraft:knockback",
    "minecraft:fire_aspect",
    "minecraft:looting",
    "minecraft:sweeping_edge",
    "minecraft:efficiency",
    "minecraft:silk_touch",
    "minecraft:unbreaking",
    "minecraft:fortune",
    "minecraft:power",
    "minecraft:punch",
    "minecraft:flame",
    "minecraft:infinity",
    "minecraft:luck_of_the_sea",
    "minecraft:lure",
    "minecraft:loyalty",
    "minecraft:impaling",
    "minecraft:riptide",
    "minecraft:channeling",
    "minecraft:multishot",
    "minecraft:quick_charge",
    "minecraft:piercing",
    "minecraft:density",
    "minecraft:breach",
    "minecraft:lunge",
    "minecraft:binding_curse",
    "minecraft:vanishing_curse",
    SWIFT_SNEAK,
    SOUL_SPEED,
    "minecraft:frost_walker",
    "minecraft:mending",
    "minecraft:wind_burst",
];

pub fn on_random_loot(enchantment: &str) -> bool {
    ENCHANTMENTS.contains(&enchantment)
        && !CHEST_ONLY_BOOKS.contains(&enchantment)
        && enchantment != "minecraft:wind_burst"
}

pub fn enchantment(id: &str) -> Option<&'static str> {
    ENCHANTMENTS.iter().copied().find(|e| *e == id)
}

fn loot_items() -> impl Iterator<Item = &'static str> {
    STRUCTURES.iter().filter_map(|k| match k.loot {
        Some(Loot::Item(i)) => Some(i),
        _ => None,
    })
}

pub fn holds_of(stacks: &[(&str, Vec<(&str, u32)>)]) -> (Vec<Loot>, Vec<(&'static str, u32)>) {
    let mut holds: Vec<Loot> = Vec::new();
    let mut books: Vec<(&'static str, u32)> = Vec::new();
    for (item, enchantments) in stacks {
        let mut hold = |l: Loot| {
            if !holds.contains(&l) {
                holds.push(l);
            }
        };
        if let Some(i) = loot_items().find(|i| i == item).or_else(|| super::loot::chest_item(item)) {
            hold(Loot::Item(i));
        }
        if *item == ENCHANTED_BOOK {
            for (e, level) in enchantments {
                if let Some(e) = enchantment(e) {
                    hold(Loot::Book(e));
                    books.push((e, *level));
                }
            }
        }
    }
    (holds, books)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Container {
    #[default]
    Chest,
    Pot,
    Sand,
    Cart,
    Vault,
    TrialSpawner,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chest {
    pub at: [i32; 3],
    pub container: Container,
    pub holds: Vec<Loot>,
    pub books: Vec<(&'static str, u32)>,
    pub wanted: bool,
    pub wanted_item: bool,
}

impl Chest {
    pub fn chosen<'a, 'b>(&'a self, chosen: &'a [&'b str]) -> impl Iterator<Item = (&'static str, u32)> + 'a {
        self.books
            .iter()
            .copied()
            .filter(move |(e, _)| chosen.iter().any(|s| s == e) && self.holds.contains(&Loot::Book(e)))
    }

    pub fn chosen_items<'a, 'b>(&'a self, chosen: &'a [&'b str]) -> impl Iterator<Item = &'static str> + 'a {
        self.holds.iter().filter_map(move |l| match l {
            Loot::Item(i) if chosen.iter().any(|s| s == i) => Some(*i),
            _ => None,
        })
    }

    fn mark(&mut self, books: &[&'static str], items: &[&'static str]) {
        self.wanted = books.iter().any(|b| self.holds.contains(&Loot::Book(b)));
        self.wanted_item = items.iter().any(|i| self.holds.contains(&Loot::Item(i)));
    }
}

macro_rules! kind {
    ($key:literal, $dim:expr, $set:literal, $placement:expr, [$($name:literal),*], $icon:literal, $color:literal, $reach:literal) => {
        StructureKind { key: $key, dimension: $dim, set: $set, placement: $placement, names: &[$($name),*], icon: $icon, color: $color, ship: false, reach: $reach, loot: None }
    };
}

macro_rules! books {
    ($key:literal, $dim:expr, $set:expr, $placement:expr, [$($name:expr),*], $reach:expr, $random:literal, [$($only:expr),*]) => {
        StructureKind { key: $key, dimension: $dim, set: $set, placement: $placement, names: &[$($name),*], icon: ENCHANTED_BOOK,
            color: 0xFFC070FF, ship: false, reach: $reach, loot: Some(Loot::Books(Rolls { random: $random, only: &[$($only),*] })) }
    };
}

pub const EMERALD_BIOMES: [&str; 10] = [
    "minecraft:windswept_hills",
    "minecraft:windswept_gravelly_hills",
    "minecraft:windswept_forest",
    "minecraft:meadow",
    "minecraft:cherry_grove",
    "minecraft:grove",
    "minecraft:snowy_slopes",
    "minecraft:jagged_peaks",
    "minecraft:frozen_peaks",
    "minecraft:stony_peaks",
];

macro_rules! items {
    ($key:literal, $dim:expr, $set:expr, $placement:expr, [$($name:expr),*], $reach:expr, $items:expr) => {
        StructureKind { key: $key, dimension: $dim, set: $set, placement: $placement, names: &[$($name),*], icon: "minecraft:chest",
            color: 0xFFFFA040, ship: false, reach: $reach, loot: Some(Loot::Items(&$items)) }
    };
}

pub const DUNGEONS: &str = "dungeons";
pub const DUNGEON: &str = "minecraft:monster_room";
pub const DESERT_WELLS: &str = "desert_wells";
pub const DESERT_WELL: &str = "minecraft:desert_well";
pub const OMINOUS_VAULTS: &str = "ominous_vaults";
pub const OMINOUS_VAULT: &str = "minecraft:ominous_vault";
pub const TRIAL_SPAWNERS: &str = "trial_spawners";
pub const TRIAL_SPAWNER: &str = "minecraft:trial_spawner";
pub const FEATURE_TABLES: [(&str, &str, &str); 2] = [
    ("minecraft:chests/simple_dungeon", DUNGEONS, DUNGEON),
    ("minecraft:archaeology/desert_well", DESERT_WELLS, DESERT_WELL),
];
pub const FEATURE_REACH: i32 = SPAWNER_TILES * SPAWNER_TILE * 16;

pub static STRUCTURES: [StructureKind; SETS.len() + biomes::KINDS.len()] = {
    let mut out = [SETS[0]; SETS.len() + biomes::KINDS.len()];
    let mut i = 0;
    while i < out.len() {
        out[i] = if i < SETS.len() { SETS[i] } else { biomes::KINDS[i - SETS.len()] };
        i += 1;
    }
    out
};

const SETS: [StructureKind; 60] = [
    kind!(
        "village",
        OVERWORLD,
        "villages",
        spread(34, 8, 10387312, false),
        [
            "minecraft:village_plains",
            "minecraft:village_desert",
            "minecraft:village_savanna",
            "minecraft:village_snowy",
            "minecraft:village_taiga"
        ],
        "minecraft:bell",
        0xFFFFD700,
        4000
    ),
    kind!(
        "pillager_outpost",
        OVERWORLD,
        "pillager_outposts",
        spread(32, 8, 165745296, false),
        ["minecraft:pillager_outpost"],
        "minecraft:crossbow",
        0xFFB0B0B0,
        4000
    ),
    kind!(
        "mansion",
        OVERWORLD,
        "woodland_mansions",
        spread(80, 20, 10387319, true),
        ["minecraft:mansion"],
        "minecraft:totem_of_undying",
        0xFFA0522D,
        12000
    ),
    kind!(
        "monument",
        OVERWORLD,
        "ocean_monuments",
        spread(32, 5, 10387313, true),
        ["minecraft:monument"],
        "minecraft:prismarine_shard",
        0xFF40E0D0,
        4000
    ),
    kind!(
        "stronghold",
        OVERWORLD,
        "strongholds",
        Placement::Rings,
        ["minecraft:stronghold"],
        "minecraft:ender_eye",
        0xFFB48CFF,
        30000
    ),
    kind!(
        "desert_pyramid",
        OVERWORLD,
        "desert_pyramids",
        spread(32, 8, 14357617, false),
        ["minecraft:desert_pyramid"],
        "minecraft:chiseled_sandstone",
        0xFFE8D28A,
        4000
    ),
    kind!(
        "jungle_pyramid",
        OVERWORLD,
        "jungle_temples",
        spread(32, 8, 14357619, false),
        ["minecraft:jungle_pyramid"],
        "minecraft:mossy_cobblestone",
        0xFF5FAF4F,
        4000
    ),
    kind!(
        "swamp_hut",
        OVERWORLD,
        "swamp_huts",
        spread(32, 8, 14357620, false),
        ["minecraft:swamp_hut"],
        "minecraft:cauldron",
        0xFF6A8F5A,
        4000
    ),
    kind!(
        "igloo",
        OVERWORLD,
        "igloos",
        spread(32, 8, 14357618, false),
        ["minecraft:igloo"],
        "minecraft:snow_block",
        0xFFE0F4FF,
        4000
    ),
    kind!(
        "shipwreck",
        OVERWORLD,
        "shipwrecks",
        spread(24, 4, 165745295, false),
        ["minecraft:shipwreck", "minecraft:shipwreck_beached"],
        "minecraft:oak_boat",
        0xFFC08040,
        3000
    ),
    kind!(
        "ocean_ruin",
        OVERWORLD,
        "ocean_ruins",
        spread(20, 8, 14357621, false),
        ["minecraft:ocean_ruin_cold", "minecraft:ocean_ruin_warm"],
        "minecraft:sea_pickle",
        0xFF5090C0,
        3000
    ),
    kind!(
        "buried_treasure",
        OVERWORLD,
        "buried_treasures",
        Placement::Treasures,
        ["minecraft:buried_treasure"],
        "minecraft:heart_of_the_sea",
        0xFF3070FF,
        800
    ),
    kind!(
        "ruined_portal",
        OVERWORLD,
        "ruined_portals",
        spread(40, 15, 34222645, false),
        [
            "minecraft:ruined_portal",
            "minecraft:ruined_portal_desert",
            "minecraft:ruined_portal_jungle",
            "minecraft:ruined_portal_swamp",
            "minecraft:ruined_portal_mountain",
            "minecraft:ruined_portal_ocean"
        ],
        "minecraft:crying_obsidian",
        0xFF9050E0,
        3000
    ),
    kind!(
        "ancient_city",
        OVERWORLD,
        "ancient_cities",
        spread(24, 8, 20083232, false),
        ["minecraft:ancient_city"],
        "minecraft:sculk_shrieker",
        0xFF0F6F6F,
        4000
    ),
    kind!(
        "trial_chambers",
        OVERWORLD,
        "trial_chambers",
        spread(34, 12, 94251327, false),
        ["minecraft:trial_chambers"],
        "minecraft:trial_key",
        0xFFE77C56,
        3000
    ),
    kind!(
        "trail_ruins",
        OVERWORLD,
        "trail_ruins",
        spread(34, 8, 83469867, false),
        ["minecraft:trail_ruins"],
        "minecraft:brush",
        0xFFC09070,
        4000
    ),
    kind!(
        "abandoned_camp",
        OVERWORLD,
        "abandoned_camp",
        spread(37, 8, 91231127, false),
        [
            "minecraft:abandoned_camp_bamboo_jungle",
            "minecraft:abandoned_camp_birch_forest",
            "minecraft:abandoned_camp_cherry_grove",
            "minecraft:abandoned_camp_dappled_forest",
            "minecraft:abandoned_camp_flower_forest",
            "minecraft:abandoned_camp_forest",
            "minecraft:abandoned_camp_meadow",
            "minecraft:abandoned_camp_old_growth_pine_taiga",
            "minecraft:abandoned_camp_old_growth_birch_forest",
            "minecraft:abandoned_camp_old_growth_spruce_taiga",
            "minecraft:abandoned_camp_pale_garden",
            "minecraft:abandoned_camp_savanna",
            "minecraft:abandoned_camp_snowy_taiga",
            "minecraft:abandoned_camp_sparse_jungle",
            "minecraft:abandoned_camp_swamp",
            "minecraft:abandoned_camp_taiga",
            "minecraft:abandoned_camp_windswept_forest",
            "minecraft:abandoned_camp_wooded_badlands"
        ],
        "minecraft:campfire",
        0xFFFF9030,
        4000
    ),
    kind!(
        "mineshaft",
        OVERWORLD,
        "mineshafts",
        Placement::Mineshafts,
        ["minecraft:mineshaft", "minecraft:mineshaft_mesa"],
        "minecraft:rail",
        0xFF9C7A50,
        400
    ),
    StructureKind {
        key: "emerald_mountains",
        dimension: OVERWORLD,
        set: "emerald_mountains",
        placement: Placement::Biomes,
        names: &EMERALD_BIOMES,
        icon: "minecraft:emerald_ore",
        color: 0xFF20E070,
        ship: false,
        reach: 4000,
        loot: None,
    },
    kind!(
        "fortress",
        NETHER,
        "nether_complexes",
        spread(27, 4, 30084232, false),
        ["minecraft:fortress"],
        "minecraft:nether_bricks",
        0xFFC03030,
        3000
    ),
    kind!(
        "bastion_remnant",
        NETHER,
        "nether_complexes",
        spread(27, 4, 30084232, false),
        ["minecraft:bastion_remnant"],
        "minecraft:gilded_blackstone",
        0xFFE0B030,
        3000
    ),
    StructureKind {
        key: "bastion_template",
        dimension: NETHER,
        set: "nether_complexes",
        placement: spread(27, 4, 30084232, false),
        names: &["minecraft:bastion_remnant"],
        icon: NETHERITE_UPGRADE,
        color: 0xFFFF7040,
        ship: false,
        reach: 3000,
        loot: Some(Loot::Item(NETHERITE_UPGRADE)),
    },
    StructureKind {
        key: "bastion_soul_speed",
        dimension: NETHER,
        set: "nether_complexes",
        placement: spread(27, 4, 30084232, false),
        names: &["minecraft:bastion_remnant"],
        icon: "minecraft:enchanted_book",
        color: 0xFF40C8E0,
        ship: false,
        reach: 3000,
        loot: Some(Loot::Book(SOUL_SPEED)),
    },
    kind!(
        "nether_ruined_portal",
        NETHER,
        "ruined_portals",
        spread(40, 15, 34222645, false),
        ["minecraft:ruined_portal_nether"],
        "minecraft:crying_obsidian",
        0xFF9050E0,
        3000
    ),
    kind!(
        "end_city",
        END,
        "end_cities",
        spread(20, 11, 10387313, true),
        ["minecraft:end_city"],
        "minecraft:purpur_block",
        0xFFD0A0FF,
        4000
    ),
    StructureKind {
        key: "end_ship",
        dimension: END,
        set: "end_cities",
        placement: spread(20, 11, 10387313, true),
        names: &["minecraft:end_city"],
        icon: "minecraft:elytra",
        color: 0xFFB48CFF,
        ship: true,
        reach: 4000,
        loot: None,
    },
    books!(
        "books_ancient_city",
        OVERWORLD,
        "ancient_cities",
        spread(24, 8, 20083232, false),
        ["minecraft:ancient_city"],
        4000,
        true,
        [SWIFT_SNEAK]
    ),
    books!(
        "books_mansion",
        OVERWORLD,
        "woodland_mansions",
        spread(80, 20, 10387319, true),
        ["minecraft:mansion"],
        12000,
        true,
        []
    ),
    books!("books_stronghold", OVERWORLD, "strongholds", Placement::Rings, ["minecraft:stronghold"], 30000, true, []),
    books!(
        "books_desert_pyramid",
        OVERWORLD,
        "desert_pyramids",
        spread(32, 8, 14357617, false),
        ["minecraft:desert_pyramid"],
        4000,
        true,
        []
    ),
    books!(
        "books_jungle_pyramid",
        OVERWORLD,
        "jungle_temples",
        spread(32, 8, 14357619, false),
        ["minecraft:jungle_pyramid"],
        4000,
        true,
        []
    ),
    books!(
        "books_pillager_outpost",
        OVERWORLD,
        "pillager_outposts",
        spread(32, 8, 165745296, false),
        ["minecraft:pillager_outpost"],
        4000,
        true,
        []
    ),
    books!(
        "books_ocean_ruin",
        OVERWORLD,
        "ocean_ruins",
        spread(20, 8, 14357621, false),
        ["minecraft:ocean_ruin_cold", "minecraft:ocean_ruin_warm"],
        3000,
        true,
        []
    ),
    books!(
        "books_mineshaft",
        OVERWORLD,
        "mineshafts",
        Placement::Mineshafts,
        ["minecraft:mineshaft", "minecraft:mineshaft_mesa"],
        400,
        true,
        []
    ),
    books!("books_dungeon", OVERWORLD, DUNGEONS, Placement::Features, [DUNGEON], FEATURE_REACH, true, []),
    books!(
        "books_bastion",
        NETHER,
        "nether_complexes",
        spread(27, 4, 30084232, false),
        ["minecraft:bastion_remnant"],
        3000,
        false,
        [SOUL_SPEED]
    ),
    items!(
        "items_village",
        OVERWORLD,
        "villages",
        spread(34, 8, 10387312, false),
        [
            "minecraft:village_plains",
            "minecraft:village_desert",
            "minecraft:village_savanna",
            "minecraft:village_snowy",
            "minecraft:village_taiga"
        ],
        4000,
        super::loot::VILLAGE
    ),
    items!(
        "items_pillager_outpost",
        OVERWORLD,
        "pillager_outposts",
        spread(32, 8, 165745296, false),
        ["minecraft:pillager_outpost"],
        4000,
        super::loot::PILLAGER_OUTPOST
    ),
    items!(
        "items_mansion",
        OVERWORLD,
        "woodland_mansions",
        spread(80, 20, 10387319, true),
        ["minecraft:mansion"],
        12000,
        super::loot::MANSION
    ),
    items!(
        "items_stronghold",
        OVERWORLD,
        "strongholds",
        Placement::Rings,
        ["minecraft:stronghold"],
        30000,
        super::loot::STRONGHOLD
    ),
    items!(
        "items_desert_pyramid",
        OVERWORLD,
        "desert_pyramids",
        spread(32, 8, 14357617, false),
        ["minecraft:desert_pyramid"],
        4000,
        super::loot::DESERT_PYRAMID
    ),
    items!(
        "items_jungle_pyramid",
        OVERWORLD,
        "jungle_temples",
        spread(32, 8, 14357619, false),
        ["minecraft:jungle_pyramid"],
        4000,
        super::loot::JUNGLE_PYRAMID
    ),
    items!(
        "items_igloo",
        OVERWORLD,
        "igloos",
        spread(32, 8, 14357618, false),
        ["minecraft:igloo"],
        4000,
        super::loot::IGLOO
    ),
    items!(
        "items_shipwreck",
        OVERWORLD,
        "shipwrecks",
        spread(24, 4, 165745295, false),
        ["minecraft:shipwreck", "minecraft:shipwreck_beached"],
        3000,
        super::loot::SHIPWRECK
    ),
    items!(
        "items_ocean_ruin",
        OVERWORLD,
        "ocean_ruins",
        spread(20, 8, 14357621, false),
        ["minecraft:ocean_ruin_cold", "minecraft:ocean_ruin_warm"],
        3000,
        super::loot::OCEAN_RUIN
    ),
    items!(
        "items_buried_treasure",
        OVERWORLD,
        "buried_treasures",
        Placement::Treasures,
        ["minecraft:buried_treasure"],
        800,
        super::loot::BURIED_TREASURE
    ),
    items!(
        "items_ruined_portal",
        OVERWORLD,
        "ruined_portals",
        spread(40, 15, 34222645, false),
        [
            "minecraft:ruined_portal",
            "minecraft:ruined_portal_desert",
            "minecraft:ruined_portal_jungle",
            "minecraft:ruined_portal_swamp",
            "minecraft:ruined_portal_mountain",
            "minecraft:ruined_portal_ocean"
        ],
        3000,
        super::loot::RUINED_PORTAL
    ),
    items!(
        "items_ancient_city",
        OVERWORLD,
        "ancient_cities",
        spread(24, 8, 20083232, false),
        ["minecraft:ancient_city"],
        4000,
        super::loot::ANCIENT_CITY
    ),
    items!(
        "items_trial_chambers",
        OVERWORLD,
        "trial_chambers",
        spread(34, 12, 94251327, false),
        ["minecraft:trial_chambers"],
        3000,
        super::loot::TRIAL_CHAMBERS
    ),
    items!(
        "items_trail_ruins",
        OVERWORLD,
        "trail_ruins",
        spread(34, 8, 83469867, false),
        ["minecraft:trail_ruins"],
        4000,
        super::loot::TRAIL_RUINS
    ),
    items!(
        "items_mineshaft",
        OVERWORLD,
        "mineshafts",
        Placement::Mineshafts,
        ["minecraft:mineshaft", "minecraft:mineshaft_mesa"],
        400,
        super::loot::MINESHAFT
    ),
    items!("items_dungeon", OVERWORLD, DUNGEONS, Placement::Features, [DUNGEON], FEATURE_REACH, super::loot::DUNGEON),
    items!(
        "items_desert_well",
        OVERWORLD,
        DESERT_WELLS,
        Placement::Features,
        [DESERT_WELL],
        FEATURE_REACH,
        super::loot::DESERT_WELL
    ),
    items!(
        "items_ominous_vault",
        OVERWORLD,
        OMINOUS_VAULTS,
        Placement::Features,
        [OMINOUS_VAULT],
        FEATURE_REACH,
        super::loot::OMINOUS_VAULT
    ),
    items!(
        "items_trial_spawner",
        OVERWORLD,
        TRIAL_SPAWNERS,
        Placement::Features,
        [TRIAL_SPAWNER],
        FEATURE_REACH,
        super::loot::TRIAL_SPAWNER
    ),
    items!(
        "items_abandoned_camp",
        OVERWORLD,
        "abandoned_camp",
        spread(37, 8, 91231127, false),
        [
            "minecraft:abandoned_camp_bamboo_jungle",
            "minecraft:abandoned_camp_birch_forest",
            "minecraft:abandoned_camp_cherry_grove",
            "minecraft:abandoned_camp_dappled_forest",
            "minecraft:abandoned_camp_flower_forest",
            "minecraft:abandoned_camp_forest",
            "minecraft:abandoned_camp_meadow",
            "minecraft:abandoned_camp_old_growth_pine_taiga",
            "minecraft:abandoned_camp_old_growth_birch_forest",
            "minecraft:abandoned_camp_old_growth_spruce_taiga",
            "minecraft:abandoned_camp_pale_garden",
            "minecraft:abandoned_camp_savanna",
            "minecraft:abandoned_camp_snowy_taiga",
            "minecraft:abandoned_camp_sparse_jungle",
            "minecraft:abandoned_camp_swamp",
            "minecraft:abandoned_camp_taiga",
            "minecraft:abandoned_camp_windswept_forest",
            "minecraft:abandoned_camp_wooded_badlands"
        ],
        4000,
        super::loot::ABANDONED_CAMP
    ),
    items!(
        "items_fortress",
        NETHER,
        "nether_complexes",
        spread(27, 4, 30084232, false),
        ["minecraft:fortress"],
        3000,
        super::loot::FORTRESS
    ),
    items!(
        "items_bastion_remnant",
        NETHER,
        "nether_complexes",
        spread(27, 4, 30084232, false),
        ["minecraft:bastion_remnant"],
        3000,
        super::loot::BASTION
    ),
    items!(
        "items_nether_ruined_portal",
        NETHER,
        "ruined_portals",
        spread(40, 15, 34222645, false),
        ["minecraft:ruined_portal_nether"],
        3000,
        super::loot::RUINED_PORTAL
    ),
    items!(
        "items_end_city",
        END,
        "end_cities",
        spread(20, 11, 10387313, true),
        ["minecraft:end_city"],
        4000,
        super::loot::END_CITY
    ),
];

pub fn book_kinds<'a>(books: impl IntoIterator<Item = &'a str> + Clone, dimension: &str) -> Vec<usize> {
    (0..STRUCTURES.len())
        .filter(|&k| {
            let kind = &STRUCTURES[k];
            matches!(kind.loot, Some(Loot::Books(r)) if kind.dimension == dimension && books.clone().into_iter().any(|b| r.rolls(b)))
        })
        .collect()
}

pub fn filtered_book_kinds<'a>(
    books: impl IntoIterator<Item = &'a str> + Clone,
    dimension: &str,
    sources: &BookSources,
) -> Vec<usize> {
    book_kinds(books, dimension).into_iter().filter(|&k| sources.allows_kind_key(STRUCTURES[k].key)).collect()
}

pub fn item_kinds<'a>(items: impl IntoIterator<Item = &'a str> + Clone, dimension: &str) -> Vec<usize> {
    (0..STRUCTURES.len())
        .filter(|&k| {
            let kind = &STRUCTURES[k];
            matches!(kind.loot, Some(Loot::Items(list)) if kind.dimension == dimension && items.clone().into_iter().any(|i| list.contains(&i)))
        })
        .collect()
}

pub fn filtered_item_kinds<'a>(
    items: impl IntoIterator<Item = &'a str> + Clone,
    dimension: &str,
    sources: &ItemSources,
) -> Vec<usize> {
    item_kinds(items, dimension).into_iter().filter(|&k| sources.allows_kind_key(STRUCTURES[k].key)).collect()
}

pub fn is_item_kind(kind: usize) -> bool {
    matches!(STRUCTURES[kind].loot, Some(Loot::Items(_)))
}

pub fn is_book_kind(kind: usize) -> bool {
    matches!(STRUCTURES[kind].loot, Some(Loot::Books(_)))
}

pub fn is_hidden_kind(kind: usize) -> bool {
    is_book_kind(kind) || is_item_kind(kind)
}

pub fn is_biome_kind(kind: usize) -> bool {
    biomes::sort(&STRUCTURES[kind]).is_some()
}

fn is_biome_entry(entry: &str) -> bool {
    biomes::PREFIXES.iter().any(|p| entry.starts_with(p))
}

pub fn structure_kind(entry: &str) -> Option<usize> {
    let key = if is_biome_entry(entry) { entry } else { entry.strip_prefix(STRUCTURE_PREFIX)? };
    STRUCTURES.iter().position(|k| k.key == key)
}

pub fn structure_id(kind: usize) -> String {
    let key = STRUCTURES[kind].key;
    if is_biome_kind(kind) { key.to_owned() } else { format!("{STRUCTURE_PREFIX}{key}") }
}

pub fn structure_label(key: &str) -> String {
    let key = key.strip_prefix("items_").or_else(|| key.strip_prefix("books_")).unwrap_or(key);
    match key {
        "village" => "Village".to_owned(),
        "pillager_outpost" => "Pillager Outpost".to_owned(),
        "mansion" => "Woodland Mansion".to_owned(),
        "monument" => "Ocean Monument".to_owned(),
        "stronghold" => "Stronghold (End Portal)".to_owned(),
        "desert_pyramid" => "Desert Pyramid".to_owned(),
        "jungle_pyramid" => "Jungle Temple".to_owned(),
        "swamp_hut" => "Witch Hut".to_owned(),
        "igloo" => "Igloo".to_owned(),
        "shipwreck" => "Shipwreck".to_owned(),
        "ocean_ruin" => "Ocean Ruins".to_owned(),
        "buried_treasure" => "Buried Treasure".to_owned(),
        "ruined_portal" => "Ruined Portal".to_owned(),
        "ancient_city" => "Ancient City".to_owned(),
        "trial_chambers" => "Trial Chambers".to_owned(),
        "trail_ruins" => "Trail Ruins".to_owned(),
        "abandoned_camp" => "Abandoned Camp".to_owned(),
        "mineshaft" => "Mineshaft".to_owned(),
        "emerald_mountains" => "Emerald Mountains".to_owned(),
        "fortress" => "Nether Fortress".to_owned(),
        "bastion_remnant" => "Bastion".to_owned(),
        "bastion_template" => "Bastion: Netherite Upgrade".to_owned(),
        "bastion_soul_speed" => "Bastion: Soul Speed Book".to_owned(),
        "nether_ruined_portal" => "Ruined Portal (Nether)".to_owned(),
        "end_city" => "End City".to_owned(),
        "end_ship" => "End Ship (Elytra)".to_owned(),
        "dungeon" => "Dungeon".to_owned(),
        "desert_well" => "Desert Well".to_owned(),
        "ominous_vault" => "Ominous Vault".to_owned(),
        "trial_spawner" => "Trial Spawner".to_owned(),
        "bastion" => "Bastion".to_owned(),
        other => {
            let short = other.split(':').last().unwrap_or(other);
            short
                .split('_')
                .filter(|w| !w.is_empty())
                .map(|w| {
                    let mut c = w.chars();
                    match c.next() {
                        Some(f) => format!("{}{}", f.to_uppercase(), c.as_str()),
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
    }
}

pub fn structure_catalog(biomes: bool, name: impl Fn(usize) -> String) -> Vec<Entry> {
    STRUCTURES
        .iter()
        .enumerate()
        .filter(|(i, _)| !is_hidden_kind(*i) && is_biome_kind(*i) == biomes)
        .map(|(i, k)| Entry { id: structure_id(i), name: name(i), icon: k.icon.to_owned(), face: None })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Structure {
    pub set: &'static str,
    pub name: String,
    pub chunk: [i32; 2],
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub ship: Option<([i32; 3], [i32; 3])>,
    pub chests: Option<Vec<Chest>>,
    pub library: Option<[i32; 3]>,
    pub abandoned: bool,
}

impl StructureKind {
    pub fn matches(&self, s: &Structure) -> bool {
        self.may_match(s) && (self.loot.is_none() || self.chests(s).next().is_some())
    }

    pub fn chests<'a>(&self, s: &'a Structure) -> impl Iterator<Item = [i32; 3]> + 'a {
        let loot = self.loot;
        s.chests
            .iter()
            .flatten()
            .filter(move |c| match loot {
                Some(Loot::Books(_)) => c.wanted,
                Some(Loot::Items(_)) => c.wanted_item,
                Some(l) => c.holds.contains(&l),
                None => false,
            })
            .map(|c| c.at)
    }

    pub fn may_match(&self, s: &Structure) -> bool {
        s.set == self.set
            && self.names.contains(&s.name.as_str())
            && (!self.ship || s.ship.is_some())
            && (self.loot.is_none() || s.chests.is_none() || self.chests(s).next().is_some())
    }

    pub fn at(&self, s: &Structure) -> [f64; 3] {
        if self.loot.is_some()
            && let Some(c) = self.chests(s).next()
        {
            return block_center(c);
        }
        let (min, max) = if self.ship { s.ship.unwrap_or((s.min, s.max)) } else { (s.min, s.max) };
        std::array::from_fn(|i| f64::from(min[i] + max[i] + 1) / 2.0)
    }

    pub fn candidates(&self, seed: i64, at: [f64; 2], rings: &[[i32; 2]]) -> Vec<[i32; 2]> {
        self.candidates_in(seed, at, rings, self.reach)
    }

    pub fn candidates_in(&self, seed: i64, at: [f64; 2], rings: &[[i32; 2]], reach: i32) -> Vec<[i32; 2]> {
        let (px, pz) = (at[0].floor() as i32, at[1].floor() as i32);
        let near = |c: &[i32; 2]| {
            let (dx, dz) = (i64::from(c[0] * 16 + 8 - px), i64::from(c[1] * 16 + 8 - pz));
            dx * dx + dz * dz
        };
        let blocks = reach;
        let reach = i64::from(blocks).pow(2);
        let mut out: Vec<[i32; 2]> = match self.placement {
            Placement::Spread(s) => {
                let size = s.spacing * 16;
                let (sx, sz) = (px.div_euclid(size), pz.div_euclid(size));
                let r = blocks / size + 1;
                (-r..=r).flat_map(|dx| (-r..=r).map(move |dz| s.start(seed, [sx + dx, sz + dz]))).collect()
            }
            Placement::Mineshafts | Placement::Treasures => {
                let (cx, cz) = (px >> 4, pz >> 4);
                let r = blocks.min(TREASURE_REACH) / 16 + 1;
                (-r..=r)
                    .flat_map(|dx| (-r..=r).map(move |dz| [cx + dx, cz + dz]))
                    .filter(|&c| self.placement.may_start(seed, c))
                    .collect()
            }
            Placement::Rings => rings.to_vec(),
            Placement::Biomes | Placement::Features => Vec::new(),
        };
        out.retain(|c| near(c) <= reach);
        out.sort_by_key(near);
        out
    }
}

pub const ASK_PER_JOB: usize = 16;
pub const MAX_REACH: i32 = 50_000;
pub const TREASURE_REACH: i32 = 4_000;
pub const LOOT_JOBS: usize = 4;

#[derive(Default)]
pub struct Laid {
    pub seed: Option<i64>,
    pub dimension: &'static str,
    pub asked: std::collections::HashSet<(&'static str, [i32; 2])>,
    pub found: Vec<Structure>,
    pub rings: Option<Vec<[i32; 2]>>,
    pub busy: bool,
    pub loot_running: Vec<(&'static str, [i32; 2], String)>,
    pub reach: BTreeMap<usize, i32>,
    pub biome_busy: bool,
    pub places: BTreeMap<usize, Vec<Structure>>,
    pub biomes_done: Option<(Vec<usize>, [i32; 2], usize)>,
    pub books: Vec<&'static str>,
    pub items: Vec<&'static str>,
    pub generation: u64,
}

impl Laid {
    pub fn reset(&mut self, seed: Option<i64>, dimension: &'static str) {
        let generation = self.generation + 1;
        let books = std::mem::take(&mut self.books);
        let items = std::mem::take(&mut self.items);
        *self = Self { seed, dimension, generation, books, items, ..Self::default() };
    }

    pub fn set_books(&mut self, books: Vec<&'static str>) {
        if books == self.books {
            return;
        }
        self.books = books;
        self.reach.retain(|&k, _| !is_book_kind(k));
        for i in 0..self.found.len() {
            self.mark(i);
        }
    }

    pub fn set_items(&mut self, items: Vec<&'static str>) {
        if items == self.items {
            return;
        }
        self.items = items;
        self.reach.retain(|&k, _| !is_item_kind(k));
        for i in 0..self.found.len() {
            self.mark(i);
        }
    }

    pub fn put_chests(&mut self, i: usize, chests: Vec<Chest>) {
        self.found[i].chests = Some(chests);
        self.mark(i);
    }

    fn mark(&mut self, i: usize) {
        for c in self.found[i].chests.iter_mut().flatten() {
            c.mark(&self.books, &self.items);
        }
    }

    pub fn todo(&self, kinds: &[usize], seed: i64, at: [f64; 2], count: usize) -> Vec<(&'static str, [i32; 2])> {
        let rings = self.rings.as_deref().unwrap_or(&[]);
        let mut per_kind: Vec<std::vec::IntoIter<[i32; 2]>> = Vec::new();
        let mut out: Vec<(&'static str, [i32; 2])> = Vec::new();
        let kinds: Vec<usize> =
            kinds.iter().copied().filter(|&k| STRUCTURES[k].placement != Placement::Biomes).collect();
        for &k in &kinds {
            let kind = &STRUCTURES[k];
            let mut found = 0;
            let mut todo = Vec::new();
            for c in kind.candidates_in(seed, at, rings, self.reach_of(k)) {
                if found >= count {
                    break;
                }
                if self.asked.contains(&(kind.set, c)) {
                    found += usize::from(self.found.iter().any(|s| s.chunk == c && kind.may_match(s)));
                } else {
                    todo.push(c);
                    if todo.len() >= ASK_PER_JOB {
                        break;
                    }
                }
            }
            per_kind.push(todo.into_iter());
        }
        let sets: Vec<&'static str> = kinds.iter().map(|&k| STRUCTURES[k].set).collect();
        while out.len() < ASK_PER_JOB {
            let mut any = false;
            for (i, it) in per_kind.iter_mut().enumerate() {
                if let Some(c) = it.next() {
                    any = true;
                    if !out.contains(&(sets[i], c)) && out.len() < ASK_PER_JOB {
                        out.push((sets[i], c));
                    }
                }
            }
            if !any {
                break;
            }
        }
        out
    }

    pub fn put_features(&mut self, features: &[Structure], gone: &[[i32; 3]]) {
        for f in features {
            if self.found.iter().any(|s| s.set == f.set && s.chunk == f.chunk && s.name == f.name) {
                continue;
            }
            let mut f = f.clone();
            if let Some(chests) = f.chests.as_mut() {
                chests.retain(|c| !gone.contains(&c.at));
            }
            self.found.push(f);
            self.mark(self.found.len() - 1);
        }
    }

    pub fn features_short(&self, kinds: &[usize], at: [f64; 3], left: f64, count: usize) -> bool {
        kinds.iter().filter(|&&k| STRUCTURES[k].placement == Placement::Features).any(|&k| {
            let kind = &STRUCTURES[k];
            self.found.iter().filter(|s| kind.matches(s) && flat_distance(at, kind.at(s)) <= left).count() < count
        })
    }

    pub fn keep_in_chest(&mut self, at: [i32; 3], keep: &[Loot]) {
        for c in self.found.iter_mut().filter_map(|f| f.chests.as_mut()).flatten().filter(|c| c.at == at) {
            c.holds.retain(|l| keep.contains(l));
            c.mark(&self.books, &self.items);
        }
    }

    pub fn set_chest(&mut self, at: [i32; 3], holds: &[Loot]) {
        for c in self.found.iter_mut().filter_map(|f| f.chests.as_mut()).flatten().filter(|c| c.at == at) {
            c.holds = holds.to_vec();
            c.mark(&self.books, &self.items);
        }
    }

    pub fn cart_near(&self, p: [f64; 3]) -> Option<[i32; 3]> {
        let d = |c: &Chest| (0..3).map(|k| (f64::from(c.at[k]) + 0.5 - p[k]).powi(2)).sum::<f64>();
        self.found
            .iter()
            .filter_map(|f| f.chests.as_ref())
            .flatten()
            .filter(|c| c.container == Container::Cart && d(c) <= CART_NEAR * CART_NEAR)
            .min_by(|a, b| d(a).total_cmp(&d(b)))
            .map(|c| c.at)
    }

    pub fn chest_at(&self, at: [i32; 3]) -> Option<&Chest> {
        self.found.iter().filter_map(|f| f.chests.as_ref()).flatten().find(|c| c.at == at)
    }

    pub fn loot_todo(&self, kinds: &[usize], at: [f64; 3], count: usize) -> Option<usize> {
        let mut best: Option<(f64, usize)> = None;
        for &k in kinds {
            let kind = &STRUCTURES[k];
            if kind.loot.is_none() {
                continue;
            }
            let mut near: Vec<(f64, usize)> = (0..self.found.len())
                .filter(|&i| kind.may_match(&self.found[i]))
                .map(|i| (flat_distance(at, kind.at(&self.found[i])), i))
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut known = 0;
            for (d, i) in near {
                if known >= count {
                    break;
                }
                if self.found[i].chests.is_some() {
                    known += 1;
                } else if !self.loot_running(i) {
                    if best.is_none_or(|(b, _)| d < b) {
                        best = Some((d, i));
                    }
                    break;
                }
            }
        }
        best.map(|(_, i)| i)
    }

    pub fn loot_running(&self, i: usize) -> bool {
        let f = &self.found[i];
        self.loot_running.iter().any(|(set, chunk, name)| *set == f.set && *chunk == f.chunk && *name == f.name)
    }

    pub fn loot_busy(&self) -> bool {
        !self.loot_running.is_empty()
    }

    pub fn reach_of(&self, k: usize) -> i32 {
        self.reach.get(&k).copied().unwrap_or(STRUCTURES[k].reach)
    }

    pub fn grow_reach(&mut self, kinds: &[usize], seed: i64, at: [f64; 3], count: usize) -> bool {
        let rings = self.rings.as_deref().unwrap_or(&[]);
        let mut grown = Vec::new();
        for &k in kinds.iter().filter(|&&k| is_hidden_kind(k)) {
            let kind = &STRUCTURES[k];
            let reach = self.reach_of(k);
            if reach >= MAX_REACH
                || matches!(kind.placement, Placement::Rings | Placement::Biomes | Placement::Features)
            {
                continue;
            }
            let holders = self.found.iter().filter(|s| kind.matches(s)).count();
            let pending = self.found.iter().any(|s| kind.may_match(s) && s.chests.is_none());
            if holders >= count || pending {
                continue;
            }
            let all_asked = kind
                .candidates_in(seed, [at[0], at[2]], rings, reach)
                .iter()
                .all(|c| self.asked.contains(&(kind.set, *c)));
            if all_asked {
                grown.push((k, (reach + reach / 2).min(MAX_REACH)));
            }
        }
        let any = !grown.is_empty();
        self.reach.extend(grown);
        any
    }

    pub fn loot_progress(&self, kinds: &[usize]) -> (usize, i32) {
        let hidden: Vec<usize> = kinds.iter().copied().filter(|&k| is_hidden_kind(k)).collect();
        let of = |s: &Structure| {
            hidden.iter().any(|&k| STRUCTURES[k].set == s.set && STRUCTURES[k].names.contains(&s.name.as_str()))
        };
        let looked = self.found.iter().filter(|s| s.chests.is_some() && of(s)).count();
        (looked, hidden.iter().map(|&k| self.reach_of(k)).max().unwrap_or(0))
    }

    pub fn biomes_wanted(&self, kinds: &[usize], at: [f64; 2], count: usize) -> bool {
        let cell = biomes::cell_of(at);
        !kinds.is_empty() && !self.biomes_done.as_ref().is_some_and(|(k, c, n)| k == kinds && *c == cell && *n == count)
    }

    pub fn put_places(&mut self, mut places: BTreeMap<usize, Vec<Structure>>, pin: Option<Pin>) {
        if let Some(p) = pin
            && let Some(kept) = self.place(p).cloned()
        {
            let of = places.entry(p.kind).or_default();
            if !of.iter().any(|s| s.chunk == p.chunk) {
                of.push(kept);
            }
        }
        self.places = places;
    }

    pub fn place(&self, pin: Pin) -> Option<&Structure> {
        let k = &STRUCTURES[pin.kind];
        if k.placement == Placement::Biomes {
            return self.places.get(&pin.kind)?.iter().find(|s| s.chunk == pin.chunk);
        }
        self.found.iter().find(|s| s.chunk == pin.chunk && k.matches(s))
    }

    pub fn nearest(&self, kind: usize, at: [f64; 3], count: usize) -> Vec<&Structure> {
        let k = &STRUCTURES[kind];
        let mut out: Vec<&Structure> = if k.placement == Placement::Biomes {
            self.places.get(&kind).into_iter().flatten().collect()
        } else {
            self.found.iter().filter(|s| k.matches(s)).collect()
        };
        out.sort_by(|a, b| flat_distance(at, k.at(a)).total_cmp(&flat_distance(at, k.at(b))));
        out.truncate(count);
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elytra {
    Here,
    Gone,
}

pub const FRAMELESS_SCANS: u32 = 4;
pub const EMPTY_LOOKS: u32 = 2;
pub const FRAMELESS_NEAR: f64 = 48.0;

pub fn judge_ship(frames: &[bool], near: bool, misses: &mut u32) -> Option<Elytra> {
    if frames.iter().any(|e| *e) {
        *misses = 0;
        return Some(Elytra::Here);
    }
    if !frames.is_empty() {
        *misses += 1;
        return (*misses >= EMPTY_LOOKS).then_some(Elytra::Gone);
    }
    if !near {
        *misses = 0;
        return None;
    }
    *misses += 1;
    (*misses >= FRAMELESS_SCANS).then_some(Elytra::Gone)
}

pub const CHESTLESS_LOOKS: u32 = 2;
pub const CHEST_WATCH: f64 = 160.0;
pub const CART_SEEN: f64 = 24.0;
pub const CART_NEAR: f64 = 3.0;

pub fn can_miss(kind: Container, distance: f64) -> bool {
    kind != Container::Cart || distance <= CART_SEEN
}

pub fn judge_chest(container: bool, misses: &mut u32) -> Option<bool> {
    if container {
        *misses = 0;
        return Some(true);
    }
    *misses += 1;
    (*misses >= CHESTLESS_LOOKS).then_some(false)
}

pub fn still_holds(holds: &[Loot], stacks: &[(&str, Vec<&str>)]) -> Vec<Loot> {
    holds.iter().copied().filter(|l| stacks.iter().any(|(i, e)| l.is(i, e))).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub at: [i32; 3],
    pub ticks: u32,
    pub read: Option<OpenRead>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenRead {
    pub at: [i32; 3],
    pub all: Vec<Loot>,
    pub holds: Vec<Loot>,
    pub books: Vec<(&'static str, u32)>,
    pub seen: Option<Elytra>,
}

pub const OPEN_SETTLE: u32 = 4;

pub fn chests_line(chests: &BTreeMap<[i32; 3], Elytra>) -> String {
    chests
        .iter()
        .map(|(c, e)| format!("{}:{}:{}:{}", c[0], c[1], c[2], u8::from(*e == Elytra::Here)))
        .collect::<Vec<_>>()
        .join("|")
}

pub fn chests_read(text: &str) -> BTreeMap<[i32; 3], Elytra> {
    text.split('|')
        .filter_map(|t| {
            let mut it = t.split(':').map(|n| n.trim().parse::<i32>().ok());
            let (x, y, z, e) = (it.next()??, it.next()??, it.next()??, it.next()??);
            Some(([x, y, z], if e == 1 { Elytra::Here } else { Elytra::Gone }))
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flash {
    pub good: bool,
    pub text: String,
    pub left: u32,
}

pub const FLASH_FRAMES: u32 = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin {
    pub kind: usize,
    pub chunk: [i32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: [f64; 2],
    pub dir: [f64; 2],
}

impl Line {
    pub fn cross(&self, other: &Self) -> Option<[f64; 2]> {
        let d = self.dir[0] * other.dir[1] - self.dir[1] * other.dir[0];
        if d.abs() < 0.05 {
            return None;
        }
        let (wx, wz) = (other.from[0] - self.from[0], other.from[1] - self.from[1]);
        let t = (wx * other.dir[1] - wz * other.dir[0]) / d;
        let u = (wx * self.dir[1] - wz * self.dir[0]) / d;
        (t > 0.0 && u > 0.0).then(|| [self.from[0] + t * self.dir[0], self.from[1] + t * self.dir[1]])
    }
}

pub fn eye_guess(lines: &[Line]) -> Option<[f64; 2]> {
    let mut best: Option<(f64, [f64; 2])> = None;
    for (i, a) in lines.iter().enumerate() {
        for b in &lines[i + 1..] {
            let angle = (a.dir[0] * b.dir[1] - a.dir[1] * b.dir[0]).abs();
            if let Some(at) = a.cross(b)
                && best.is_none_or(|(w, _)| angle > w)
            {
                best = Some((angle, at));
            }
        }
    }
    Some(best?.1)
}

pub fn ships_line(ships: &BTreeMap<[i32; 2], Elytra>) -> String {
    ships
        .iter()
        .map(|(c, e)| format!("{}:{}:{}", c[0], c[1], u8::from(*e == Elytra::Here)))
        .collect::<Vec<_>>()
        .join("|")
}

pub fn ships_read(text: &str) -> BTreeMap<[i32; 2], Elytra> {
    text.split('|')
        .filter_map(|t| {
            let mut it = t.split(':').map(|n| n.trim().parse::<i32>().ok());
            let (x, z, e) = (it.next()??, it.next()??, it.next()??);
            Some(([x, z], if e == 1 { Elytra::Here } else { Elytra::Gone }))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Mobs,
    Blocks,
    Items,
    Structures,
    Books,
    Biomes,
}

impl Tab {
    pub const ALL: [Tab; 6] = [Tab::Mobs, Tab::Blocks, Tab::Items, Tab::Structures, Tab::Books, Tab::Biomes];

    pub fn of(entry: &str) -> Tab {
        if entry.starts_with(BLOCK_PREFIX) || entry.starts_with(SPAWNER_PREFIX) {
            Tab::Blocks
        } else if entry.starts_with(ITEM_PREFIX) {
            Tab::Items
        } else if entry.starts_with(STRUCTURE_PREFIX) {
            Tab::Structures
        } else if entry.starts_with(BOOK_PREFIX) {
            Tab::Books
        } else if is_biome_entry(entry) {
            Tab::Biomes
        } else {
            Tab::Mobs
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::Mobs => "Mobs",
            Tab::Blocks => "Blocks",
            Tab::Items => "Items",
            Tab::Structures => "Structures",
            Tab::Books => "Loot Books",
            Tab::Biomes => "Biomes",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub face: Option<String>,
}

pub fn mob_catalog(
    mobs: Vec<(String, String, String)>,
    players: &[(String, String)],
    all: &str,
    everyone: &str,
) -> Vec<Entry> {
    let head = "minecraft:player_head".to_owned();
    let mut out = vec![
        Entry { id: ALL_MOBS.into(), name: all.into(), icon: "minecraft:spawner".into(), face: None },
        Entry { id: PLAYER.into(), name: everyone.into(), icon: head.clone(), face: None },
    ];
    let mut names: Vec<&(String, String)> = players.iter().collect();
    names.sort_by_key(|(n, _)| n.to_lowercase());
    names.dedup_by_key(|(n, _)| n.to_lowercase());
    out.extend(names.into_iter().filter_map(|(n, _skin)| {
        let id = normalize(&format!("{PLAYER_PREFIX}{n}"))?;
        Some(Entry { id, name: n.clone(), icon: head.clone(), face: Some(n.clone()) })
    }));
    let mut mobs: Vec<_> = mobs.into_iter().filter(|(id, _, _)| id != PLAYER).collect();
    mobs.sort_by(|a, b| (a.2 != "monster", a.1.to_lowercase()).cmp(&(b.2 != "monster", b.1.to_lowercase())));
    out.extend(mobs.into_iter().map(|(id, name, _)| {
        let icon = format!("{id}_spawn_egg");
        Entry { id, name, icon, face: None }
    }));
    out
}

pub fn thing_catalog(things: impl Iterator<Item = (String, String)>, prefix: &str, all: &str) -> Vec<Entry> {
    let mut seen = BTreeSet::new();
    let every = (prefix == ITEM_PREFIX).then(|| Entry {
        id: ALL_ITEMS.into(),
        name: all.into(),
        icon: "minecraft:bundle".into(),
        face: None,
    });
    every
        .into_iter()
        .chain(
            things
                .filter(|(id, _)| !matches!(id.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"))
                .filter(|(id, _)| seen.insert(id.clone()))
                .filter_map(|(id, name)| {
                    let entry = normalize(&format!("{prefix}{id}"))?;
                    Some(Entry { id: entry, name, icon: id, face: None })
                }),
        )
        .collect()
}

pub fn with_spawners(
    mut blocks: Vec<Entry>,
    known: impl Fn(&str) -> bool,
    name: impl Fn(&str) -> String,
) -> Vec<Entry> {
    let at = blocks.iter().position(|e| e.id == format!("{BLOCK_PREFIX}minecraft:spawner")).map_or(0, |i| i + 1);
    let spawners = SPAWNER_MOBS.into_iter().filter(|m| known(m)).map(|m| Entry {
        id: format!("{SPAWNER_PREFIX}{m}"),
        name: name(m),
        icon: format!("{m}_spawn_egg"),
        face: None,
    });
    blocks.splice(at..at, spawners.collect::<Vec<_>>());
    blocks
}

pub fn shown_entries(catalog: &[Entry], settings: &Settings, query: &str, only_chosen: bool) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    catalog
        .iter()
        .enumerate()
        .filter(|(_, e)| !only_chosen || settings.shown.0.contains(&e.id) || settings.hunted.0.contains(&e.id))
        .filter(|(_, e)| query.is_empty() || e.id.contains(&query) || e.name.to_lowercase().contains(&query))
        .map(|(i, _)| i)
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct DrawnBlock {
    pub at: [i32; 3],
    pub state: u32,
    pub hunted: bool,
    pub name: Option<String>,
}

/// Persisted list row exposed in Structures/Biomes/Loot Books found views.
#[derive(Clone, Debug, PartialEq)]
pub struct ListRow {
    pub text: String,
    pub subtitle: String,
    pub distance: Option<i64>,
    pub color: u32,
    pub kind: Option<usize>,
    pub chunk: Option<[i32; 2]>,
    pub stream_level: Option<usize>,
}

#[derive(Default)]
pub struct SeedEspState {
    settings: Option<Settings>,
    pub loaded: bool,
    pub dirty: bool,
    pub esp: bool,
    pub hunting: bool,
    pub hunt: Hunt,
    pub targets: Vec<Target>,
    pub quiet: u32,
    pub glow: HashMap<u32, u32>,
    pub blocks: BlockScan,
    pub seed_blocks: SeedBlocks,
    pub drawn: Vec<DrawnBlock>,
    pub catalogs: [Vec<Entry>; 6],
    pub laid: Laid,
    pub foreseen: Foreseen,
    pub world: Option<i64>,
    pub seed: Option<i64>,
    pub pin: Option<Pin>,
    pub flash: Option<Flash>,
    pub frameless: HashMap<[i32; 2], u32>,
    pub eyes: BTreeSet<u32>,
    pub eye_lines: Vec<Line>,
    pub books: Books,
    pub clicked_block: Option<[i32; 3]>,
    pub clicked_cart: Option<u32>,
    pub opened: Option<Opened>,
    pub standing: BTreeSet<[i32; 3]>,
    pub chestless: HashMap<[i32; 3], u32>,
    pub list_rows: [Vec<ListRow>; 6],
}

impl SeedEspState {
    pub fn settings(&mut self) -> &mut Settings {
        self.settings.get_or_insert_with(Settings::default)
    }

    pub fn settings_ref(&self) -> Settings {
        self.settings.clone().unwrap_or_default()
    }

    pub fn change<R>(&mut self, f: impl FnOnce(&mut Settings) -> R) -> R {
        self.dirty = true;
        f(self.settings())
    }

    pub fn through_walls(&self) -> bool {
        let glows = |s: &Settings| {
            s.look(Tab::Mobs).style.glows() || s.look(Tab::Items).style.glows() || s.look(Tab::Books).style.glows()
        };
        self.hunting || (self.esp && self.settings.as_ref().is_none_or(glows))
    }
}

static STATE: Mutex<Option<SeedEspState>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<SeedEspState>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn state<R>(f: impl FnOnce(&mut SeedEspState) -> R) -> R {
    f(lock().get_or_insert_with(SeedEspState::default))
}

pub fn settings() -> Settings {
    state(|s| s.settings_ref())
}

pub fn change<R>(f: impl FnOnce(&mut Settings) -> R) -> R {
    state(|s| s.change(f))
}

pub fn glow(id: u32) -> Option<u32> {
    state(|s| s.glow.get(&id).copied())
}

#[cfg(test)]
mod tests {
    use super::super::blocks::seed_block_targets;
    use super::super::sources::{BookSource, ItemSource};
    use super::*;

    #[test]
    fn normalizes_entries_and_filters_sources() {
        assert_eq!(normalize("Zombie").as_deref(), Some("minecraft:zombie"));
        assert_eq!(normalize("block:Diamond_Ore").as_deref(), Some("block:minecraft:diamond_ore"));

        let mut item_src = ItemSources::none();
        assert!(!item_src.allows_dropped());
        item_src.toggle(ItemSource::DesertPyramid);
        item_src.toggle(ItemSource::Dropped);
        assert!(item_src.allows_dropped());

        let apple = "minecraft:enchanted_golden_apple";
        let kinds: Vec<&'static str> =
            filtered_item_kinds([apple], OVERWORLD, &item_src).into_iter().map(|k| STRUCTURES[k].key).collect();
        assert_eq!(kinds, ["items_desert_pyramid"]);

        let mut book_src = BookSources::none();
        book_src.toggle(BookSource::Stronghold);
        let bkinds: Vec<&'static str> = filtered_book_kinds(["minecraft:mending"], OVERWORLD, &book_src)
            .into_iter()
            .map(|k| STRUCTURES[k].key)
            .collect();
        assert_eq!(bkinds, ["books_stronghold"]);
    }

    #[test]
    fn settings_round_trip_with_sources_and_by_seed() {
        let mut s = Settings::default();
        s.blocks_by_seed = false;
        s.range = 16;
        s.item_sources.toggle(ItemSource::Dropped);
        s.book_sources.toggle(BookSource::Bastion);
        s.shown.toggle("block:minecraft:ancient_debris");
        s.hunted.toggle("structure:end_ship");
        let back = Settings::deserialize(&s.serialize());
        assert_eq!(back.blocks_by_seed, false);
        assert_eq!(back.range, 16);
        assert!(!back.item_sources.allows_dropped());
        assert!(!back.book_sources.contains(BookSource::Bastion));
        assert!(back.shown.0.contains("block:minecraft:ancient_debris"));
        assert!(back.hunted.0.contains("structure:end_ship"));
    }

    #[test]
    fn arbitrary_seed_blocks_accept_any_block_respect_caps_and_suppression() {
        let targets = seed_block_targets(
            ["block:minecraft:diamond_ore", "block:obsidian", "block:minecraft:spawner"].into_iter(),
            false,
        );
        assert_eq!(targets, vec!["minecraft:diamond_ore", "minecraft:obsidian"]);

        let mut sb = SeedBlocks::default();
        sb.sync(Some(12345), OVERWORLD, targets);
        assert_eq!(sb.next_chunk([0, 0], 4), Some([0, 0]));
        let many: Vec<_> = (0..50).map(|i| ([i % 16, -50 + i / 16, 0], "minecraft:diamond_ore".to_owned())).collect();
        sb.put_chunk([0, 0], many);
        assert_eq!(sb.chunks[&[0, 0]].len(), 32, "per chunk cap 32");
        sb.suppress([0, -50, 0]);
        let hits = sb.hits([0.0, 0.0, 0.0], |id| (id == "minecraft:diamond_ore", false));
        assert_eq!(hits.len(), 31);
        assert!(!hits.iter().any(|h| h.pos == [0, -50, 0]));
    }
}
