//! World seed state, structure clue scanners, persistence (`seed_cracker.txt`, `seeds.txt`),
//! and SeedCrackerX `known_seeds.txt` import. Free of game types.

use super::crack;
use std::collections::{BTreeMap, BTreeSet};

/// Abstract block kinds read by clue scanners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Purpur,
    PurpurPillar,
    Obsidian,
    Sandstone,
    BlueTerracotta,
    Cobble,
    SprucePlanks,
    OakLog,
    Cauldron,
    Furnace,
    CraftingTable,
    WhiteCarpet,
    SeaLantern,
    NetherBricks,
    Air,
    CaveAir,
    Fluid,
    CryingObsidian,
    BlackstoneBricks,
    EndGateway,
    EndPortalFrame,
    Other,
    Unloaded,
}

pub fn kind_of_block(name: &str) -> Kind {
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "purpur_block" => Kind::Purpur,
        "purpur_pillar" => Kind::PurpurPillar,
        "obsidian" => Kind::Obsidian,
        "sandstone" => Kind::Sandstone,
        "blue_terracotta" => Kind::BlueTerracotta,
        "cobblestone" | "mossy_cobblestone" => Kind::Cobble,
        "spruce_planks" => Kind::SprucePlanks,
        "oak_log" => Kind::OakLog,
        "cauldron" => Kind::Cauldron,
        "furnace" => Kind::Furnace,
        "crafting_table" => Kind::CraftingTable,
        "white_carpet" => Kind::WhiteCarpet,
        "sea_lantern" => Kind::SeaLantern,
        "nether_bricks" => Kind::NetherBricks,
        "air" => Kind::Air,
        "cave_air" => Kind::CaveAir,
        "water" | "lava" => Kind::Fluid,
        "crying_obsidian" => Kind::CryingObsidian,
        "polished_blackstone_bricks" | "cracked_polished_blackstone_bricks" => Kind::BlackstoneBricks,
        "end_gateway" => Kind::EndGateway,
        "end_portal_frame" => Kind::EndPortalFrame,
        _ => Kind::Other,
    }
}

/// Heights an End city's base floor stands at.
pub const CITY_Y: std::ops::RangeInclusive<i32> = 58..=110;

pub fn city_starts_in(c: [i32; 2], block: impl Fn(i32, i32, i32) -> Kind) -> Option<bool> {
    let (ox, oz) = (c[0] * 16 + 7, c[1] * 16 + 7);
    for (sx, sz) in [(1, 1), (-1, 1), (-1, -1), (1, -1)] {
        'height: for y in CITY_Y {
            match block(ox + sx, y, oz + sz) {
                Kind::Unloaded => return None,
                Kind::Purpur => {}
                _ => continue,
            }
            for i in 1..=8 {
                for j in 1..=8 {
                    match block(ox + sx * i, y, oz + sz * j) {
                        Kind::Purpur => {}
                        Kind::Unloaded => return None,
                        _ => continue 'height,
                    }
                }
            }
            for (i, j) in [(1, 1), (1, 8), (8, 1), (8, 8)] {
                match block(ox + sx * i, y + 1, oz + sz * j) {
                    Kind::PurpurPillar => {}
                    Kind::Unloaded => return None,
                    _ => continue 'height,
                }
            }
            return Some(true);
        }
    }
    Some(false)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Temple {
    DesertPyramid,
    JungleTemple,
    SwampHut,
    Igloo,
    Monument,
}

impl Temple {
    pub const ALL: [Temple; 5] =
        [Temple::DesertPyramid, Temple::JungleTemple, Temple::SwampHut, Temple::Igloo, Temple::Monument];

    pub fn spread(self) -> crack::Spread {
        match self {
            Self::DesertPyramid => crack::DESERT_PYRAMIDS,
            Self::JungleTemple => crack::JUNGLE_TEMPLES,
            Self::SwampHut => crack::SWAMP_HUTS,
            Self::Igloo => crack::IGLOOS,
            Self::Monument => crack::MONUMENTS,
        }
    }

    pub fn code(self) -> i32 {
        self as i32
    }

    pub fn of_code(code: i32) -> Option<Self> {
        Self::ALL.get(usize::try_from(code).ok()?).copied()
    }
}

pub fn scattered_xz(dir: u8, min: [i32; 2], d: i32, lx: i32, lz: i32) -> [i32; 2] {
    match dir {
        0 => [min[0] + lx, min[1] + d - 1 - lz],
        1 => [min[0] + lx, min[1] + lz],
        2 => [min[0] + d - 1 - lz, min[1] + lx],
        _ => [min[0] + lz, min[1] + lx],
    }
}

pub fn temple_in(c: [i32; 2], block: impl Fn(i32, i32, i32) -> Kind) -> Option<Option<Temple>> {
    if crack::MONUMENTS.possible(c) {
        let m = [c[0] * 16 - 29, c[1] * 16 - 29];
        let lamps = [[27, 27], [30, 27], [27, 30], [30, 30]].map(|[dx, dz]| block(m[0] + dx, 59, m[1] + dz));
        if lamps.contains(&Kind::Unloaded) {
            return None;
        }
        if lamps.iter().all(|k| *k == Kind::SeaLantern) {
            return Some(Some(Temple::Monument));
        }
    }
    if !crack::DESERT_PYRAMIDS.possible(c) {
        return Some(None);
    }
    let min = [c[0] * 16, c[1] * 16];
    for rotation in 0..4u8 {
        let at = |x: i32, z: i32| {
            let [x, z] = match rotation {
                0 => [x, z],
                1 => [8 - z, 2 + x],
                2 => [6 - x, 10 - z],
                _ => [z - 2, 8 - x],
            };
            [min[0] + x, min[1] + z]
        };
        'y: for y in 55..=140 {
            let [x, z] = at(1, 3);
            match block(x, y, z) {
                Kind::Unloaded => return None,
                Kind::Furnace => {}
                _ => continue,
            }
            for (tx, tz, want) in [(1, 5, Kind::CraftingTable), (3, 4, Kind::WhiteCarpet), (2, 3, Kind::WhiteCarpet)] {
                let [x, z] = at(tx, tz);
                match block(x, y, z) {
                    k if k == want => {}
                    Kind::Unloaded => return None,
                    _ => continue 'y,
                }
            }
            return Some(Some(Temple::Igloo));
        }
    }
    let mid = [min[0] + 10, min[1] + 10];
    for y in 55..=130 {
        match block(mid[0], y, mid[1]) {
            Kind::Unloaded => return None,
            Kind::BlueTerracotta => {}
            _ => continue,
        }
        let corners = [[0, 0], [20, 0], [0, 20], [20, 20]].map(|[dx, dz]| block(min[0] + dx, y, min[1] + dz));
        if corners.contains(&Kind::Unloaded) {
            return None;
        }
        if corners.iter().all(|k| *k == Kind::Sandstone) {
            return Some(Some(Temple::DesertPyramid));
        }
    }
    for dir in 0..4u8 {
        let at = |lx, lz| scattered_xz(dir, min, 9, lx, lz);
        'y: for y in 50..=110 {
            let [x, z] = at(1, 1);
            match block(x, y + 1, z) {
                Kind::Unloaded => return None,
                Kind::SprucePlanks => {}
                _ => continue,
            }
            let mut checks: Vec<(i32, i32, i32, Kind)> = Vec::new();
            for lx in 1..=5 {
                for lz in 1..=7 {
                    checks.push((lx, 1, lz, Kind::SprucePlanks));
                }
            }
            for (lx, lz) in [(1, 2), (5, 2), (1, 7), (5, 7)] {
                checks.push((lx, 0, lz, Kind::OakLog));
            }
            checks.push((4, 2, 6, Kind::Cauldron));
            for (lx, ly, lz, want) in checks {
                let [x, z] = at(lx, lz);
                match block(x, y + ly, z) {
                    k if k == want => {}
                    Kind::Unloaded => return None,
                    _ => continue 'y,
                }
            }
            return Some(Some(Temple::SwampHut));
        }
    }
    for dir in [1u8, 3] {
        let at = |lx, lz| scattered_xz(dir, min, 15, lx, lz);
        'y: for y in 46..=126 {
            match block(min[0], y, min[1]) {
                Kind::Unloaded => return None,
                Kind::Cobble => {}
                _ => continue,
            }
            for lx in 0..12 {
                for lz in 0..15 {
                    let [x, z] = at(lx, lz);
                    match block(x, y, z) {
                        Kind::Cobble => {}
                        Kind::Unloaded => return None,
                        _ => continue 'y,
                    }
                }
            }
            let outside = (0..12).all(|lx| {
                let [x, z] = at(lx, -1);
                block(x, y, z) == Kind::Cobble
            });
            if !outside {
                return Some(Some(Temple::JungleTemple));
            }
        }
    }
    Some(None)
}

pub fn fortress_starts_in(c: [i32; 2], block: impl Fn(i32, i32, i32) -> Kind) -> Option<bool> {
    let (x0, z0) = (c[0] * 16 + 2, c[1] * 16 + 2);
    if [[x0, z0], [x0 + 18, z0], [x0, z0 + 18], [x0 + 18, z0 + 18]]
        .iter()
        .any(|p| block(p[0], 64, p[1]) == Kind::Unloaded)
    {
        return None;
    }
    let walls: Vec<i32> = (0..=7).chain(11..=18).collect();
    'y: for y in 20..=120 {
        if block(x0 + 9, y, z0 + 9) != Kind::NetherBricks || block(x0 + 9, y + 1, z0 + 9) != Kind::Air {
            continue;
        }
        let mut wrong = 0;
        let mut check = |x: i32, y: i32, z: i32, want: Kind| {
            if block(x, y, z) != want {
                wrong += 1;
            }
            wrong <= 6
        };
        for t in 0..=18 {
            let ok = check(x0 + t, y, z0 + 9, Kind::NetherBricks)
                && check(x0 + 9, y, z0 + t, Kind::NetherBricks)
                && check(x0 + t, y + 1, z0 + 9, Kind::Air)
                && check(x0 + 9, y + 1, z0 + t, Kind::Air);
            if !ok {
                continue 'y;
            }
        }
        for &t in &walls {
            let ok = check(x0 + 7, y + 1, z0 + t, Kind::NetherBricks)
                && check(x0 + 11, y + 1, z0 + t, Kind::NetherBricks)
                && check(x0 + t, y + 1, z0 + 7, Kind::NetherBricks)
                && check(x0 + t, y + 1, z0 + 11, Kind::NetherBricks);
            if !ok {
                continue 'y;
            }
        }
        let corners = [[x0, z0], [x0 + 18, z0], [x0, z0 + 18], [x0 + 18, z0 + 18]];
        if corners.iter().filter(|p| block(p[0], y, p[1]) == Kind::NetherBricks).count() <= 1 {
            return Some(true);
        }
    }
    Some(false)
}

pub fn mineshaft_in(c: [i32; 2], block: impl Fn(i32, i32, i32) -> Kind) -> Option<bool> {
    let (x0, z0) = (c[0] * 16 + 2, c[1] * 16 + 2);
    if block(x0, 0, z0) == Kind::Unloaded {
        return None;
    }
    let solid = |k: Kind| !matches!(k, Kind::Air | Kind::CaveAir | Kind::Fluid | Kind::Unloaded);
    for y in -63..=120 {
        if (1..=3).any(|dy| block(x0 + 3, y + dy, z0 + 3) != Kind::CaveAir) {
            continue;
        }
        let mut other = 0;
        'room: for dy in 1..=3 {
            for dx in 0..8 {
                for dz in 0..8 {
                    if block(x0 + dx, y + dy, z0 + dz) != Kind::CaveAir {
                        other += 1;
                        if other > 8 {
                            break 'room;
                        }
                    }
                }
            }
        }
        if other > 8 {
            continue;
        }
        let west = (0..8).filter(|&dz| solid(block(x0 - 1, y + 2, z0 + dz))).count();
        let north = (0..8).filter(|&dx| solid(block(x0 + dx, y + 2, z0 - 1))).count();
        if west >= 4 && north >= 4 {
            return Some(true);
        }
    }
    Some(false)
}

pub fn gateway_mask(block: impl Fn(i32, i32, i32) -> Kind) -> Option<u32> {
    let mut mask = 0;
    for i in 0..20 {
        let [x, z] = crack::gateway_xz(i);
        let mut open = false;
        for dx in -1..=1 {
            for dz in -1..=1 {
                for y in 74..=76 {
                    match block(x + dx, y, z + dz) {
                        Kind::Unloaded => return None,
                        Kind::EndGateway => open = true,
                        _ => {}
                    }
                }
            }
        }
        if open {
            mask |= 1 << i;
        }
    }
    Some(mask)
}

pub const PORTAL_FRAMES: [[i8; 4]; 91] = [
    [-10, -5, 1, 12],
    [-10, -3, 1, 11],
    [-9, -5, 2, 6],
    [-8, -3, 1, 11],
    [-8, -3, 3, 6],
    [-8, -2, 1, 4],
    [-7, -4, 2, 6],
    [-7, -4, 3, 6],
    [-6, -4, 2, 5],
    [-5, -3, 2, 6],
    [-4, -2, 0, 4],
    [-3, -3, 1, 4],
    [-2, 8, 5, 10],
    [-2, 8, 16, 21],
    [-2, 9, 3, 8],
    [-2, 9, 18, 23],
    [-1, 3, 1, 3],
    [-1, 3, 7, 9],
    [0, 2, 2, 6],
    [0, 5, 4, 15],
    [1, 4, 2, 6],
    [1, 4, 3, 3],
    [1, 4, 9, 9],
    [1, 5, -3, -1],
    [1, 5, 3, 5],
    [1, 11, 6, 13],
    [1, 11, 19, 26],
    [1, 12, -7, -2],
    [1, 12, 8, 13],
    [2, 4, 0, 4],
    [2, 4, 3, 6],
    [2, 5, -3, -3],
    [2, 5, 2, 4],
    [2, 5, 3, 3],
    [2, 5, 12, 14],
    [2, 6, -7, -4],
    [2, 6, -5, -3],
    [2, 6, 1, 4],
    [2, 6, 3, 5],
    [2, 6, 4, 7],
    [2, 6, 11, 13],
    [2, 6, 12, 15],
    [2, 7, 5, 15],
    [2, 8, 1, 4],
    [2, 8, 2, 5],
    [2, 12, -5, 0],
    [2, 12, 6, 11],
    [3, 3, 1, 4],
    [3, 3, 2, 5],
    [3, 5, 2, 6],
    [3, 6, -8, -5],
    [3, 6, -6, -4],
    [3, 6, 0, 6],
    [3, 6, 2, 5],
    [3, 6, 3, 6],
    [3, 6, 4, 6],
    [3, 6, 10, 16],
    [3, 8, 1, 11],
    [3, 8, 3, 6],
    [3, 10, 1, 11],
    [4, 6, 2, 5],
    [4, 7, -10, -4],
    [4, 7, 0, 6],
    [4, 7, 2, 5],
    [4, 7, 2, 6],
    [4, 7, 3, 6],
    [4, 7, 3, 8],
    [4, 7, 13, 16],
    [4, 7, 14, 19],
    [4, 9, 4, 7],
    [5, 8, -9, -4],
    [5, 8, 2, 7],
    [5, 9, -12, -8],
    [5, 9, 2, 6],
    [5, 9, 16, 20],
    [5, 10, 1, 12],
    [5, 15, -10, -3],
    [5, 15, 3, 10],
    [6, 8, 2, 6],
    [6, 13, 5, 15],
    [9, 9, 2, 5],
    [11, 13, 2, 6],
    [12, 14, 3, 6],
    [12, 15, 2, 6],
    [12, 18, 2, 5],
    [13, 18, 5, 15],
    [14, 17, 2, 5],
    [15, 20, 4, 7],
    [15, 20, 4, 15],
    [19, 23, 2, 6],
    [19, 26, 5, 15],
];

pub fn portal_chunks(blocks: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let Some(first) = blocks.first() else {
        return Vec::new();
    };
    let (mut lo, mut hi) = (*first, *first);
    for b in blocks {
        for i in 0..2 {
            lo[i] = lo[i].min(b[i]);
            hi[i] = hi[i].max(b[i]);
        }
    }
    let mut out = BTreeSet::new();
    for f in PORTAL_FRAMES {
        let (x0, x1, z0, z1) = (i32::from(f[0]), i32::from(f[1]), i32::from(f[2]), i32::from(f[3]));
        let (bx, bz) = ((hi[0] - x1)..=(lo[0] - x0), (hi[1] - z1)..=(lo[1] - z0));
        let xs: Vec<i32> = bx.filter(|v| v.rem_euclid(16) == 0).map(|v| v.div_euclid(16)).collect();
        for z in bz.filter(|v| v.rem_euclid(16) == 0).map(|v| v.div_euclid(16)) {
            for &x in &xs {
                out.insert([x, z]);
            }
        }
    }
    out.into_iter().collect()
}

pub fn clusters(points: &[[i32; 2]], gap: i32) -> Vec<Vec<[i32; 2]>> {
    let mut groups: Vec<Vec<[i32; 2]>> = Vec::new();
    for &p in points {
        let near: Vec<usize> = (0..groups.len())
            .filter(|&g| groups[g].iter().any(|q| (q[0] - p[0]).abs() <= gap && (q[1] - p[1]).abs() <= gap))
            .collect();
        let mut merged = vec![p];
        for &g in near.iter().rev() {
            merged.extend(groups.swap_remove(g));
        }
        groups.push(merged);
    }
    groups
}

pub const BASTION_REACH: i32 = 8;
pub const BASTION_BRICKS: usize = 150;

pub fn bastion_windows(chunks: &[[i32; 2]]) -> Vec<([i32; 2], [i32; 2])> {
    clusters(chunks, 12)
        .into_iter()
        .filter_map(|g| {
            let lo = [g.iter().map(|c| c[0]).min()?, g.iter().map(|c| c[1]).min()?];
            let hi = [g.iter().map(|c| c[0]).max()?, g.iter().map(|c| c[1]).max()?];
            let min = [hi[0] - BASTION_REACH, hi[1] - BASTION_REACH];
            let max = [lo[0] + BASTION_REACH, lo[1] + BASTION_REACH];
            (min[0] <= max[0] && min[1] <= max[1]).then_some((min, max))
        })
        .collect()
}

pub fn pillar_size(top: i32) -> Option<u8> {
    let h = top + 1 - 76;
    (h >= 0 && h % 3 == 0 && h / 3 <= 9).then_some((h / 3) as u8)
}

pub fn read_pillar(center: [i32; 2], block: impl Fn(i32, i32, i32) -> Kind) -> Option<Option<u8>> {
    let [cx, cz] = center;
    let mut tops: Vec<i32> = Vec::new();
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            if dx * dx + dz * dz > 5 {
                continue;
            }
            if block(cx + dx, 64, cz + dz) == Kind::Unloaded {
                return None;
            }
            if let Some(top) = (50..=140).rev().find(|&y| block(cx + dx, y, cz + dz) == Kind::Obsidian) {
                tops.push(top);
            }
        }
    }
    let mut best: Option<(usize, i32)> = None;
    for &t in &tops {
        let n = tops.iter().filter(|&&u| u == t).count();
        if best.is_none_or(|(m, b)| n > m || (n == m && t < b)) {
            best = Some((n, t));
        }
    }
    let Some((count, top)) = best else {
        return Some(None);
    };
    let Some(size) = pillar_size(top).filter(|_| count >= 7) else {
        return Some(None);
    };
    let r = 2 + i32::from(size) / 3;
    let y = top - 3;
    let sides = [[1, 0], [-1, 0], [0, 1], [0, -1]];
    let inside = sides.iter().filter(|d| block(cx + d[0] * r, y, cz + d[1] * r) == Kind::Obsidian).count();
    let outside = sides.iter().filter(|d| block(cx + d[0] * (r + 1), y, cz + d[1] * (r + 1)) != Kind::Obsidian).count();
    Some((inside >= 3 && outside >= 3).then_some(size))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Save,
    Cracked,
    Typed,
    Unchecked,
    SeedCrackerX,
}

impl Source {
    const ALL: [(Source, &'static str, &'static str); 5] = [
        (Source::Save, "save", "Singleplayer save"),
        (Source::Cracked, "cracked", "Cracked from structure clues"),
        (Source::Typed, "typed", "Manual entry (verified against server hash)"),
        (Source::Unchecked, "unchecked", "Manual entry (unverified hash mismatch)"),
        (Source::SeedCrackerX, "seedcrackerx", "Imported from SeedCrackerX"),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(s, _, _)| *s == self).map_or("cracked", |(_, n, _)| n)
    }

    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|(s, _, _)| *s == self).map_or("Cracked", |(_, _, l)| l)
    }

    pub fn read(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n, _)| *n == name.trim()).map(|(s, _, _)| *s)
    }

    /// How far a seed of this source is believed when two windows disagree.
    fn trust(self) -> u8 {
        match self {
            Self::Save => 5,
            Self::Typed => 4,
            Self::Cracked => 3,
            Self::SeedCrackerX => 2,
            Self::Unchecked => 1,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    pub seed: Option<i64>,
    pub source: Option<Source>,
    pub pillars: [Option<u8>; 10],
    pub cities: BTreeSet<[i32; 2]>,
    pub temples: BTreeSet<(i32, [i32; 2])>,
    pub fortresses: BTreeSet<[i32; 2]>,
    pub bastions: BTreeSet<[i32; 2]>,
    pub crying: BTreeSet<(u8, [i32; 2])>,
    pub mineshafts: BTreeSet<[i32; 2]>,
    pub gateways: u32,
    pub strongholds: BTreeSet<(i32, [i32; 2])>,
    /// When the player last cleared this world (Unix seconds): what was seen before is gone in every
    /// window, and a window that still holds it does not bring it back.
    pub reset: u64,
}

pub const DIM_OVERWORLD: u8 = 0;
pub const DIM_NETHER: u8 = 1;
pub const DIM_END: u8 = 2;
pub const MAX_CRYING: usize = 600;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub pillars: usize,
    pub cities: usize,
    pub gateways: usize,
    pub temples: usize,
    pub monuments: usize,
    pub mineshafts: usize,
    pub portals: usize,
    pub strongholds: usize,
    pub fortresses: usize,
    pub bastions: usize,
    pub nether_portals: usize,
}

fn chunks_line(set: &BTreeSet<[i32; 2]>) -> String {
    set.iter().map(|c| format!("{}:{}", c[0], c[1])).collect::<Vec<_>>().join("|")
}

fn chunks_read(text: &str) -> BTreeSet<[i32; 2]> {
    text.split('|')
        .filter_map(|c| {
            let (x, z) = c.split_once(':')?;
            Some([x.trim().parse().ok()?, z.trim().parse().ok()?])
        })
        .collect()
}

fn triples_read(text: &str) -> impl Iterator<Item = (i32, [i32; 2])> + '_ {
    text.split('|').filter_map(|t| {
        let mut it = t.split(':').map(|n| n.trim().parse::<i32>().ok());
        let (k, x, z) = (it.next()??, it.next()??, it.next()??);
        Some((k, [x, z]))
    })
}

impl World {
    fn portals(&self, dim: u8) -> Vec<Vec<[i32; 2]>> {
        let blocks: Vec<[i32; 2]> = self.crying.iter().filter(|(d, _)| *d == dim).map(|(_, c)| *c).collect();
        clusters(&blocks, 40)
    }

    pub fn clues(&self) -> Vec<crack::Clue> {
        use crack::Clue;
        let mut out: Vec<Clue> = self.cities.iter().map(|&c| Clue::Start(crack::END_CITIES, c)).collect();
        out.extend(self.temples.iter().filter_map(|&(k, c)| Some(Clue::Start(Temple::of_code(k)?.spread(), c))));
        out.extend(self.fortresses.iter().map(|&c| Clue::Start(crack::NETHER_COMPLEXES, c)));
        let bastions: Vec<[i32; 2]> = self.bastions.iter().copied().collect();
        out.extend(bastion_windows(&bastions).into_iter().map(|(min, max)| Clue::bastion(min, max)));
        for dim in [DIM_OVERWORLD, DIM_NETHER] {
            for portal in self.portals(dim) {
                let chunks = portal_chunks(&portal);
                if !chunks.is_empty() {
                    out.push(Clue::start_among(crack::RUINED_PORTALS, chunks));
                }
            }
        }
        out.retain(|c| !matches!(c, Clue::StartAmong { chunks, .. } if chunks.is_empty()));
        out.extend(self.mineshafts.iter().map(|&c| Clue::Mineshaft(c)));
        if self.gateways != 0 {
            out.push(Clue::Gateways(self.gateways));
        }
        out.extend(self.strongholds.iter().map(|&(reach, chunk)| Clue::Stronghold { chunk, reach }));
        out
    }

    pub fn summary(&self) -> Summary {
        let monuments = self.temples.iter().filter(|(k, _)| *k == Temple::Monument.code()).count();
        Summary {
            pillars: crack::complete_pillars(&self.pillars).iter().flatten().count(),
            cities: self.cities.len(),
            gateways: self.gateways.count_ones() as usize,
            temples: self.temples.len() - monuments,
            monuments,
            mineshafts: self.mineshafts.len(),
            portals: self.portals(DIM_OVERWORLD).len(),
            strongholds: self.strongholds.len(),
            fortresses: self.fortresses.len(),
            bastions: bastion_windows(&self.bastions.iter().copied().collect::<Vec<_>>()).len(),
            nether_portals: self.portals(DIM_NETHER).len(),
        }
    }

    pub fn note_eye_stronghold(&mut self, chunk: [i32; 2]) -> bool {
        let reach = crack::STRONGHOLD_REACH_EYES;
        if self.strongholds.contains(&(reach, chunk)) {
            return false;
        }
        self.strongholds.retain(|&(r, c)| r != reach || (c[0] - chunk[0]).abs() > 24 || (c[1] - chunk[1]).abs() > 24);
        self.strongholds.insert((reach, chunk))
    }

    pub fn note_portal_room(&mut self, chunk: [i32; 2]) -> bool {
        let reach = crack::STRONGHOLD_REACH_ROOM;
        let known = self
            .strongholds
            .iter()
            .any(|&(r, c)| r == reach && (c[0] - chunk[0]).abs() <= 6 && (c[1] - chunk[1]).abs() <= 6);
        !known && self.strongholds.insert((reach, chunk))
    }

    /// What a world that was cleared at `reset` holds: nothing.
    pub fn cleared(reset: u64) -> Self {
        Self { reset, ..Self::default() }
    }

    /// Takes in what another window or account saw of the same world: everything seen is kept, and a
    /// world cleared later than this one wins whole. Whether anything changed.
    pub fn merge(&mut self, other: &World) -> bool {
        match self.reset.cmp(&other.reset) {
            std::cmp::Ordering::Less => {
                *self = other.clone();
                return true;
            }
            std::cmp::Ordering::Greater => return false,
            std::cmp::Ordering::Equal => {}
        }
        let before = self.clone();
        if let Some(seed) = other.seed
            && (self.seed.is_none() || other.source.map_or(0, Source::trust) > self.source.map_or(0, Source::trust))
        {
            self.seed = Some(seed);
            self.source = other.source;
        }
        for (mine, theirs) in self.pillars.iter_mut().zip(other.pillars) {
            if mine.is_none() {
                *mine = theirs;
            }
        }
        self.cities.extend(&other.cities);
        self.temples.extend(&other.temples);
        self.fortresses.extend(&other.fortresses);
        self.bastions.extend(&other.bastions);
        self.mineshafts.extend(&other.mineshafts);
        self.strongholds.extend(&other.strongholds);
        for c in &other.crying {
            if self.crying.len() < MAX_CRYING {
                self.crying.insert(*c);
            }
        }
        self.gateways |= other.gateways;
        *self != before
    }

    pub fn set_seed(&mut self, seed: i64, source: Source) -> bool {
        let changed = self.seed != Some(seed) || self.source != Some(source);
        self.seed = Some(seed);
        self.source = Some(source);
        changed
    }

    pub fn clear_clues(&mut self) {
        self.pillars = [None; 10];
        self.cities.clear();
        self.temples.clear();
        self.fortresses.clear();
        self.bastions.clear();
        self.crying.clear();
        self.mineshafts.clear();
        self.gateways = 0;
        self.strongholds.clear();
    }

    pub fn line(&self) -> String {
        let pillars: Vec<String> = self.pillars.iter().map(|p| p.map_or("-".to_owned(), |s| s.to_string())).collect();
        let seed = self.seed.map_or(String::new(), |s| s.to_string());
        let source = self.source.map_or("", Source::name);
        let triples = |set: &mut dyn Iterator<Item = (i64, [i32; 2])>| {
            set.map(|(k, c)| format!("{k}:{}:{}", c[0], c[1])).collect::<Vec<_>>().join("|")
        };
        let temples = triples(&mut self.temples.iter().map(|&(k, c)| (i64::from(k), c)));
        let crying = triples(&mut self.crying.iter().map(|&(k, c)| (i64::from(k), c)));
        let strongholds = triples(&mut self.strongholds.iter().map(|&(k, c)| (i64::from(k), c)));
        format!(
            "s={seed};o={source};p={};c={};t={temples};f={};b={};y={crying};m={};g={};h={strongholds};r={}",
            pillars.join(","),
            chunks_line(&self.cities),
            chunks_line(&self.fortresses),
            chunks_line(&self.bastions),
            chunks_line(&self.mineshafts),
            self.gateways,
            self.reset,
        )
    }

    pub fn read(line: &str) -> Self {
        let mut w = Self::default();
        for part in line.split(';') {
            let Some((k, v)) = part.split_once('=') else {
                continue;
            };
            match k.trim() {
                "s" => w.seed = v.trim().parse().ok(),
                "o" => w.source = Source::read(v),
                "p" => {
                    for (slot, p) in w.pillars.iter_mut().zip(v.split(',')) {
                        *slot = p.trim().parse().ok().filter(|s: &u8| *s <= 9);
                    }
                }
                "c" => w.cities = chunks_read(v),
                "t" => w.temples = triples_read(v).filter(|(k, _)| Temple::of_code(*k).is_some()).collect(),
                "f" => w.fortresses = chunks_read(v),
                "b" => w.bastions = chunks_read(v),
                "y" => {
                    w.crying = triples_read(v)
                        .filter_map(|(k, c)| Some((u8::try_from(k).ok().filter(|d| *d <= DIM_NETHER)?, c)))
                        .collect();
                }
                "m" => w.mineshafts = chunks_read(v),
                "g" => w.gateways = v.trim().parse::<u32>().unwrap_or(0) & 0xF_FFFF,
                "h" => w.strongholds = triples_read(v).filter(|(k, _)| *k > 0).collect(),
                "r" => w.reset = v.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
        if w.seed.is_some() && w.source.is_none() {
            w.source = Some(Source::Cracked);
        }
        w
    }
}

/// Shared tab-separated seed file (`seeds.txt`).
pub struct SeedsFile;

impl SeedsFile {
    pub const NAME: &'static str = "seeds.txt";
    pub const HEADER: &'static str = "# mors-seeds 1";

    pub fn write(worlds: &BTreeMap<i64, World>) -> String {
        let mut out = format!("{}\n# hashed seed, seed, source\n", Self::HEADER);
        for (hashed, w) in worlds {
            if let Some(seed) = w.seed {
                out.push_str(&format!("{hashed}\t{seed}\t{}\n", w.source.unwrap_or(Source::Cracked).name()));
            }
        }
        out
    }

    pub fn read(text: &str) -> Vec<(i64, i64, Source)> {
        text.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .filter_map(|l| {
                let mut f = l.split('\t');
                let hashed = f.next()?.trim().parse().ok()?;
                let seed = f.next()?.trim().parse().ok()?;
                let source = f.next().and_then(Source::read).unwrap_or(Source::Cracked);
                Some((hashed, seed, source))
            })
            .collect()
    }
}

pub fn read_seedcrackerx(text: &str) -> Vec<(i64, i64)> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?.trim().parse().ok()?, f.next()?.trim().parse().ok()?))
        })
        .collect()
}

/// Parses an integer seed or Java `String.hashCode()` when non-numeric.
pub fn parse_seed(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(n) = text.parse::<i64>() {
        return Some(n);
    }
    let mut h: i32 = 0;
    for unit in text.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(i32::from(unit));
    }
    Some(i64::from(h))
}

#[derive(Clone, Debug, PartialEq)]
pub enum CrackStatus {
    Running(f32),
    NoSeed,
    TooMany,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ApplyReply {
    pub good: bool,
    pub cleared_input: bool,
    pub message: String,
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

/// Runtime state of Seed Cracker stored in `modules::States`.
#[derive(Default)]
pub struct SeedState {
    pub loaded: bool,
    pub worlds: BTreeMap<i64, World>,
    pub current: Option<i64>,
    pub crack: Option<CrackStatus>,
    pub crack_key: u64,
    pub eyes: BTreeSet<u32>,
    pub eye_lines: Vec<Line>,
    pub dirty: bool,
    pub found: Option<i64>,
    pub unchecked: Option<i64>,
    pub checked: BTreeSet<(u8, [i32; 2])>,
    /// The server sends no seed hash (zero): nothing to check a seed against, so nothing is collected.
    pub hidden: bool,
    /// Where the player is now (`DIM_*`, else `u8::MAX`), for the advice.
    pub dim: u8,
}

/// Seconds since 1970.
fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

const SAVE_HEADER: &str = "# mors-seed-cracker 1";

impl SeedState {
    pub fn world(&mut self) -> Option<&mut World> {
        let key = self.current?;
        Some(self.worlds.entry(key).or_default())
    }

    pub fn current_world(&self) -> Option<&World> {
        let key = self.current?;
        self.worlds.get(&key)
    }

    pub fn current_seed(&self) -> Option<i64> {
        self.current_world().and_then(|w| w.seed)
    }

    pub fn apply_text(&mut self, raw: &str, force: bool) -> ApplyReply {
        let Some(seed) = parse_seed(raw) else {
            return ApplyReply {
                good: false,
                cleared_input: false,
                message: crate::lang::tr("Enter a number or seed phrase.").into_owned(),
            };
        };
        let Some(hashed) = self.current else {
            return ApplyReply {
                good: false,
                cleared_input: false,
                message: crate::lang::tr("Not in a world yet.").into_owned(),
            };
        };
        let hash_matches = super::sha256::obfuscate_seed(seed) == hashed;
        let source = if hash_matches {
            Source::Typed
        } else if force || self.unchecked == Some(seed) {
            Source::Unchecked
        } else {
            self.unchecked = Some(seed);
            return ApplyReply {
                good: false,
                cleared_input: false,
                message: crate::lang::trf(
                    "Hash mismatch for {seed}: click Apply again (or .seed set {seed} force) to use anyway.",
                    &[("seed", &seed.to_string())],
                ),
            };
        };
        self.unchecked = None;
        let w = self.worlds.entry(hashed).or_default();
        self.dirty |= w.set_seed(seed, source);
        self.crack = None;
        ApplyReply {
            good: hash_matches,
            cleared_input: true,
            message: if hash_matches {
                crate::lang::trf("Seed set and verified: {seed}", &[("seed", &seed.to_string())])
            } else {
                crate::lang::trf("Seed set (hash unchecked): {seed}", &[("seed", &seed.to_string())])
            },
        }
    }

    pub fn forget_current(&mut self) -> bool {
        let Some(key) = self.current else {
            return false;
        };
        let reset = self.next_reset(key);
        self.worlds.insert(key, World::cleared(reset));
        self.crack = None;
        self.crack_key = 0;
        self.checked.clear();
        self.eye_lines.clear();
        self.unchecked = None;
        self.dirty = true;
        true
    }

    /// A reset time later than any this world has had.
    fn next_reset(&self, key: i64) -> u64 {
        unix_now().max(self.worlds.get(&key).map_or(0, |w| w.reset) + 1)
    }

    pub fn rescan_current(&mut self) -> bool {
        let Some(key) = self.current else {
            return false;
        };
        let reset = self.next_reset(key);
        self.worlds.insert(key, World::cleared(reset));
        self.crack = None;
        self.crack_key = 0;
        self.checked.clear();
        self.eye_lines.clear();
        self.unchecked = None;
        self.dirty = true;
        true
    }

    pub fn progress_info(&self) -> (String, usize, f64, bool) {
        let Some(w) = self.current_world() else {
            return ("0%".to_owned(), 0, 0.0, false);
        };
        let clues = w.clues();
        let plan = crack::plan(&w.pillars, &clues);
        let pillars =
            usize::from(crack::complete_pillars(&w.pillars).iter().flatten().count() >= crack::PILLARS_SEEN_MIN);
        (format!("{:.0}%", plan.progress * 100.0), clues.len() + pillars, plan.bits, plan.ready)
    }

    /// The line the HUD shows while the seed is unknown; empty when there is nothing to say.
    pub fn status_line(&self) -> String {
        super::advice::advise(self).hud
    }

    pub fn eye_guess_apart(&self, apart: f64) -> Option<[f64; 2]> {
        let lines = &self.eye_lines;
        let mut best: Option<(f64, [f64; 2])> = None;
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                let angle = (a.dir[0] * b.dir[1] - a.dir[1] * b.dir[0]).abs();
                if let Some(at) = a.cross(b)
                    && angle >= apart
                    && best.is_none_or(|(w, _)| angle > w)
                {
                    best = Some((angle, at));
                }
            }
        }
        Some(best?.1)
    }

    pub fn save_text(&self) -> String {
        let mut out = format!("{SAVE_HEADER}\n");
        for (k, w) in &self.worlds {
            out.push_str(&format!("w{k}={}\n", w.line()));
        }
        out
    }

    pub fn load_text(&mut self, text: &str) {
        self.worlds.clear();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=')
                && let Some(hashed) = k.trim().strip_prefix('w').and_then(|s| s.parse::<i64>().ok())
            {
                // A zero hash is a server that sends none: every such server shared this entry once.
                if hashed != 0 {
                    self.worlds.insert(hashed, World::read(v));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_seeds_check_hash_and_double_apply() {
        let hashed = super::super::sha256::obfuscate_seed(12345);
        let mut s = SeedState { current: Some(hashed), ..SeedState::default() };
        let r = s.apply_text(" 12345 ", false);
        assert!(r.good && r.cleared_input);
        assert_eq!(s.current_seed(), Some(12345));
        assert_eq!(s.current_world().and_then(|w| w.source), Some(Source::Typed));

        // Mismatch warns once, then accepts on second apply.
        let warn = s.apply_text("999", false);
        assert!(!warn.good && !warn.cleared_input);
        assert_eq!(s.current_seed(), Some(12345));
        let ok = s.apply_text("999", false);
        assert!(!ok.good && ok.cleared_input);
        assert_eq!(s.current_seed(), Some(999));
        assert_eq!(s.current_world().and_then(|w| w.source), Some(Source::Unchecked));
    }

    #[test]
    fn text_seeds_match_java_hashcode() {
        assert_eq!(parse_seed("-42"), Some(-42));
        assert_eq!(parse_seed("Hello"), Some(69609650));
        assert_eq!(parse_seed("   "), None);
    }

    #[test]
    fn state_and_seeds_file_round_trip() {
        let mut w = World { seed: Some(-42), source: Some(Source::Typed), ..World::default() };
        w.pillars[3] = Some(7);
        w.cities.insert([3, -40]);
        w.temples.insert((Temple::SwampHut.code(), [40, -7]));
        w.fortresses.insert([-3, 9]);
        w.bastions.insert([30, 31]);
        w.crying.insert((DIM_NETHER, [300, 7]));
        w.crying.insert((DIM_OVERWORLD, [5, 6]));
        w.mineshafts.insert([1, -1]);
        w.gateways = 0b1001;
        w.strongholds.insert((crack::STRONGHOLD_REACH_EYES, [-90, 40]));
        assert_eq!(World::read(&w.line()), w);

        let mut s = SeedState::default();
        s.worlds.insert(123, w.clone());
        let saved = s.save_text();
        let mut loaded = SeedState::default();
        loaded.load_text(&saved);
        assert_eq!(loaded.worlds.get(&123), Some(&w));

        let txt = SeedsFile::write(&s.worlds);
        assert!(txt.starts_with(SeedsFile::HEADER));
        assert_eq!(SeedsFile::read(&txt), vec![(123, -42, Source::Typed)]);
        assert_eq!(read_seedcrackerx("123\t-456\texample.org\n"), vec![(123, -456)]);
    }

    #[test]
    fn two_eyes_cross_accurately() {
        let target = [1000.0, 400.0];
        let toward = |from: [f64; 2]| {
            let (dx, dz) = (target[0] - from[0], target[1] - from[1]);
            let l = (dx * dx + dz * dz).sqrt();
            Line { from, dir: [dx / l, dz / l] }
        };
        let s = SeedState { eye_lines: vec![toward([0.0, 0.0]), toward([0.0, 300.0])], ..SeedState::default() };
        let [x, z] = s.eye_guess_apart(0.2).unwrap();
        assert!((x - 1000.0).abs() < 1e-6 && (z - 400.0).abs() < 1e-6);
    }

    #[test]
    fn temple_and_fortress_detectors() {
        let crossing = |x: i32, y: i32, z: i32| {
            let (x0, z0) = (4 * 16 + 2, -7 * 16 + 2);
            let lx = x - x0;
            let lz = z - z0;
            if y == 70 && ((lx == 9 && (0..=18).contains(&lz)) || (lz == 9 && (0..=18).contains(&lx))) {
                Kind::NetherBricks
            } else if y == 71 && ((lx == 9 && (0..=18).contains(&lz)) || (lz == 9 && (0..=18).contains(&lx))) {
                Kind::Air
            } else if y == 71
                && (((lx == 7 || lx == 11) && ((0..=7).contains(&lz) || (11..=18).contains(&lz)))
                    || ((lz == 7 || lz == 11) && ((0..=7).contains(&lx) || (11..=18).contains(&lx))))
            {
                Kind::NetherBricks
            } else if y > 71 {
                Kind::Air
            } else {
                Kind::Other
            }
        };
        assert_eq!(fortress_starts_in([4, -7], crossing), Some(true));
        assert_eq!(fortress_starts_in([5, -7], crossing), Some(false));
    }

    fn world(f: impl FnOnce(&mut World)) -> World {
        let mut w = World::default();
        f(&mut w);
        w
    }

    #[test]
    fn worlds_merge_the_same_in_any_order() {
        let a = world(|w| {
            w.pillars[0] = Some(4);
            w.cities.insert([1, 2]);
            w.gateways = 0b01;
            w.mineshafts.insert([5, 5]);
        });
        let b = world(|w| {
            w.pillars[1] = Some(9);
            w.cities.insert([3, 4]);
            w.gateways = 0b10;
            w.temples.insert((Temple::Igloo.code(), [7, 7]));
            w.set_seed(42, Source::Cracked);
        });
        let (mut ab, mut ba) = (a.clone(), b.clone());
        assert!(ab.merge(&b) && ba.merge(&a));
        assert_eq!(ab, ba);
        assert_eq!(
            (ab.seed, ab.gateways, ab.cities.len(), ab.pillars[..2].to_vec()),
            (Some(42), 0b11, 2, vec![Some(4), Some(9)])
        );
        assert!(!ab.merge(&b) && !ab.merge(&a), "nothing new the second time");
    }

    #[test]
    fn a_trusted_seed_beats_a_guess_and_a_later_clear_beats_old_clues() {
        let mut w = world(|w| {
            w.set_seed(1, Source::Unchecked);
        });
        w.merge(&world(|w| {
            w.set_seed(2, Source::Typed);
        }));
        assert_eq!((w.seed, w.source), (Some(2), Some(Source::Typed)));
        w.merge(&world(|w| {
            w.set_seed(3, Source::Unchecked);
        }));
        assert_eq!(w.seed, Some(2));

        // One window clears the world; another still holds clues from before.
        let mut stale = world(|w| {
            w.cities.insert([9, 9]);
        });
        let cleared = World::cleared(100);
        assert!(stale.merge(&cleared));
        assert_eq!(stale, cleared);
        let mut fresh = cleared.clone();
        assert!(!fresh.merge(&world(|w| {
            w.cities.insert([9, 9]);
        })));
        assert!(fresh.cities.is_empty());
        assert_eq!(World::read(&cleared.line()).reset, 100);
    }

    #[test]
    fn forget_and_rescan_leave_a_mark_the_other_windows_obey() {
        let mut s = SeedState { current: Some(5), ..SeedState::default() };
        s.worlds.insert(
            5,
            world(|w| {
                w.cities.insert([1, 1]);
            }),
        );
        assert!(s.rescan_current());
        let reset = s.worlds[&5].reset;
        assert!(reset > 0 && s.worlds[&5].cities.is_empty());
        assert!(s.forget_current() && s.worlds[&5].reset > reset);
    }

    #[test]
    fn a_zero_hash_is_never_a_world() {
        let mut loaded = SeedState::default();
        loaded.load_text("# mors-seed-cracker 1\nw0=s=5;o=typed\nw9=s=6;o=typed\n");
        assert_eq!(loaded.worlds.keys().copied().collect::<Vec<_>>(), vec![9]);
    }
}
