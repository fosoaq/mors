//! Recovers the 64-bit world seed from multi-dimension structure clues and the server's
//! obfuscated seed hash (`BiomeManager.obfuscateSeed`).

use std::f64::consts::PI;
use std::sync::atomic::AtomicBool;

mod nice;
mod search;

const MULTIPLIER: u64 = 0x5_DEEC_E66D;
const ADDEND: u64 = 0xB;
const MASK: u64 = (1 << 48) - 1;
/// Modular inverse of MULTIPLIER modulo 2^48: steps the LCG back.
const INVERSE: u64 = 0xDFE0_5BCB_1365;

/// `java.util.Random`, matching vanilla `LegacyRandomSource`.
#[derive(Clone, Copy, Debug)]
pub struct JavaRandom(u64);

impl JavaRandom {
    pub fn new(seed: i64) -> Self {
        Self((seed as u64 ^ MULTIPLIER) & MASK)
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
        (self.0 >> (48 - bits)) as i32
    }

    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound.isolate_lowest_one() == bound {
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

    pub fn next_double(&mut self) -> f64 {
        let high = i64::from(self.next(26)) << 27;
        (high + i64::from(self.next(27))) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// `WorldgenRandom.setLargeFeatureSeed`.
    pub fn large_feature(seed: i64, x: i32, z: i32) -> Self {
        let mut r = Self::new(seed);
        let (a, b) = (r.next_long(), r.next_long());
        Self::new(i64::from(x).wrapping_mul(a) ^ i64::from(z).wrapping_mul(b) ^ seed)
    }
}

fn step_back(state: u64) -> u64 {
    state.wrapping_sub(ADDEND).wrapping_mul(INVERSE) & MASK
}

/// `WorldgenRandom.setLargeFeatureWithSalt`'s seed.
fn region_seed(seed: i64, gx: i32, gz: i32, salt: i32) -> i64 {
    i64::from(gx)
        .wrapping_mul(341873128712)
        .wrapping_add(i64::from(gz).wrapping_mul(132897987541))
        .wrapping_add(seed)
        .wrapping_add(i64::from(salt))
}

/// A structure set's random spread placement (`structure_sets.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    pub spacing: i32,
    pub separation: i32,
    pub salt: i32,
    pub triangular: bool,
}

pub const END_CITIES: Spread = Spread { spacing: 20, separation: 11, salt: 10387313, triangular: true };
pub const MONUMENTS: Spread = Spread { spacing: 32, separation: 5, salt: 10387313, triangular: true };
pub const DESERT_PYRAMIDS: Spread = Spread { spacing: 32, separation: 8, salt: 14357617, triangular: false };
pub const IGLOOS: Spread = Spread { spacing: 32, separation: 8, salt: 14357618, triangular: false };
pub const JUNGLE_TEMPLES: Spread = Spread { spacing: 32, separation: 8, salt: 14357619, triangular: false };
pub const SWAMP_HUTS: Spread = Spread { spacing: 32, separation: 8, salt: 14357620, triangular: false };
/// Fortresses and bastions share one set; every sector holds one of them.
pub const NETHER_COMPLEXES: Spread = Spread { spacing: 27, separation: 4, salt: 30084232, triangular: false };
/// Ruined portals, Overworld and Nether alike.
pub const RUINED_PORTALS: Spread = Spread { spacing: 40, separation: 15, salt: 34222645, triangular: false };

impl Spread {
    pub const fn limit(self) -> i32 {
        self.spacing - self.separation
    }

    /// Placement sector holding chunk `c`.
    pub fn sector(self, c: [i32; 2]) -> [i32; 2] {
        [c[0].div_euclid(self.spacing), c[1].div_euclid(self.spacing)]
    }

    /// Potential start chunk for this set in `sector` (`getPotentialStructureChunk`).
    pub fn start(self, seed: i64, sector: [i32; 2]) -> [i32; 2] {
        let mut r = JavaRandom::new(region_seed(seed, sector[0], sector[1], self.salt));
        let limit = self.limit();
        let spread = |r: &mut JavaRandom| {
            if self.triangular { (r.next_int(limit) + r.next_int(limit)) / 2 } else { r.next_int(limit) }
        };
        let sx = spread(&mut r);
        let sz = spread(&mut r);
        [sector[0] * self.spacing + sx, sector[1] * self.spacing + sz]
    }

    pub fn starts_at(self, seed: i64, c: [i32; 2]) -> bool {
        self.start(seed, self.sector(c)) == c
    }

    /// Whether chunk `c` can hold a start at its offset inside its sector.
    pub fn possible(self, c: [i32; 2]) -> bool {
        c.iter().all(|v| v.rem_euclid(self.spacing) < self.limit())
    }

    /// Low bits of each axis offset controlled purely by the seed's low 20 bits.
    pub fn lift_bits(self) -> u32 {
        let limit = self.limit();
        if self.triangular || limit & (limit - 1) == 0 { 0 } else { limit.trailing_zeros().min(3) }
    }

    /// Approximate information gained per start, in bits.
    pub fn bits(self) -> f64 {
        let b = 2.0 * f64::from(self.limit()).log2();
        if self.triangular { b - 0.55 } else { b }
    }
}

/// `legacy_type_3`'s per-chunk mineshaft probability.
pub const MINESHAFT_CHANCE: f32 = 0.004;

/// One worldgen observation that the seed must explain.
#[derive(Clone, Debug, PartialEq)]
pub enum Clue {
    /// A structure of the set starts in this chunk.
    Start(Spread, [i32; 2]),
    /// A structure of the set starts in one of `chunks` (covering `sectors`).
    StartAmong { set: Spread, chunks: Vec<[i32; 2]>, sectors: Vec<[i32; 2]> },
    /// A bastion: its Nether-complexes start lies within `min..=max` chunks and selects bastion (>= 2).
    Bastion { min: [i32; 2], max: [i32; 2], sectors: Vec<[i32; 2]> },
    /// A mineshaft starts in this chunk.
    Mineshaft([i32; 2]),
    /// Open End gateways around the main island (20-bit mask by index).
    Gateways(u32),
    /// A stronghold starts within `reach` chunks of this chunk.
    Stronghold { chunk: [i32; 2], reach: i32 },
}

fn sectors_of(set: Spread, chunks: impl IntoIterator<Item = [i32; 2]>) -> Vec<[i32; 2]> {
    let mut out: Vec<[i32; 2]> = chunks.into_iter().map(|c| set.sector(c)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

impl Clue {
    pub fn start_among(set: Spread, chunks: Vec<[i32; 2]>) -> Self {
        let chunks: Vec<[i32; 2]> = chunks.into_iter().filter(|c| set.possible(*c)).collect();
        let sectors = sectors_of(set, chunks.iter().copied());
        Self::StartAmong { set, chunks, sectors }
    }

    pub fn bastion(min: [i32; 2], max: [i32; 2]) -> Self {
        let corners = [[min[0], min[1]], [min[0], max[1]], [max[0], min[1]], [max[0], max[1]]];
        let (lo, hi) = (NETHER_COMPLEXES.sector(min), NETHER_COMPLEXES.sector(max));
        let mut sectors = sectors_of(NETHER_COMPLEXES, corners);
        sectors.retain(|s| (lo[0]..=hi[0]).contains(&s[0]) && (lo[1]..=hi[1]).contains(&s[1]));
        Self::Bastion { min, max, sectors }
    }

    /// Whether the low 48 bits of `seed` match this clue.
    pub fn holds(&self, seed: i64) -> bool {
        match self {
            Self::Start(set, c) => set.starts_at(seed, *c),
            Self::StartAmong { set, chunks, sectors } => sectors.iter().any(|&s| chunks.contains(&set.start(seed, s))),
            Self::Bastion { min, max, sectors } => sectors.iter().any(|&s| {
                let c = NETHER_COMPLEXES.start(seed, s);
                (min[0]..=max[0]).contains(&c[0])
                    && (min[1]..=max[1]).contains(&c[1])
                    && JavaRandom::large_feature(seed, c[0], c[1]).next_int(5) >= 2
            }),
            Self::Mineshaft(c) => {
                JavaRandom::large_feature(seed, c[0], c[1]).next_double() < f64::from(MINESHAFT_CHANCE)
            }
            Self::Gateways(mask) => gateways_open(seed, *mask),
            Self::Stronghold { chunk, reach } => stronghold_near(seed, *chunk, *reach),
        }
    }

    /// Approximate entropy reduction in bits.
    pub fn bits(&self) -> f64 {
        match self {
            Self::Start(set, _) => set.bits(),
            Self::StartAmong { set, chunks, .. } => (set.bits() - (chunks.len().max(1) as f64).log2()).max(0.0),
            Self::Bastion { min, max, .. } => {
                let area = f64::from((max[0] - min[0] + 1).max(1)) * f64::from((max[1] - min[1] + 1).max(1));
                let sector = f64::from(NETHER_COMPLEXES.limit()).powi(2);
                (5.0f64 / 3.0).log2() + (sector / area).log2().max(0.0)
            }
            Self::Mineshaft(_) => -f64::from(MINESHAFT_CHANCE).log2(),
            Self::Gateways(mask) => {
                let k = mask.count_ones().min(20) as usize;
                (0..k).map(|i| ((20 - i) as f64 / (i + 1) as f64).log2()).sum()
            }
            Self::Stronghold { reach, .. } => {
                if *reach <= STRONGHOLD_REACH_EYES {
                    3.5
                } else {
                    2.0
                }
            }
        }
    }

    fn cost(&self) -> f64 {
        match self {
            Self::Start(set, _) => 2.0 + if set.triangular { 2.0 } else { 0.0 },
            Self::StartAmong { sectors, .. } => 2.0 * sectors.len().max(1) as f64,
            Self::Bastion { sectors, .. } => 9.0 * sectors.len().max(1) as f64,
            Self::Mineshaft(_) => 7.0,
            Self::Gateways(mask) => 1.0 + f64::from(mask.count_ones()),
            Self::Stronghold { .. } => 40.0,
        }
    }

    fn lift(&self) -> Option<(Spread, [i32; 2], u32)> {
        match self {
            Self::Start(set, c) if set.lift_bits() > 0 => Some((*set, *c, set.lift_bits())),
            _ => None,
        }
    }
}

/// Center column of End gateway `i` around the main island (radius 96, y 75).
pub fn gateway_xz(i: usize) -> [i32; 2] {
    let angle = 2.0 * (-PI + PI / 20.0 * i as f64);
    [(96.0 * angle.cos()).floor() as i32, (96.0 * angle.sin()).floor() as i32]
}

fn gateways_open(seed: i64, mask: u32) -> bool {
    let k = mask.count_ones() as usize;
    if k == 0 || k >= 20 {
        return true;
    }
    let mut order: [u8; 20] = std::array::from_fn(|i| i as u8);
    let mut r = JavaRandom::new(seed);
    for step in 0..k {
        let i = 20 - step;
        let j = r.next_int(i as i32) as usize;
        order.swap(i - 1, j);
        if mask & (1 << order[i - 1]) == 0 {
            return false;
        }
    }
    true
}

/// Stronghold from eye-of-ender triangulation.
pub const STRONGHOLD_REACH_EYES: i32 = 10;
/// Stronghold from an observed portal room.
pub const STRONGHOLD_REACH_ROOM: i32 = 19;

fn stronghold_near(seed: i64, chunk: [i32; 2], reach: i32) -> bool {
    const COUNT: i32 = 128;
    const DISTANCE: f64 = 32.0;
    let far = f64::from(chunk[0]).hypot(f64::from(chunk[1])) + f64::from(reach) * 1.5 + 2.0;
    let mut random = JavaRandom::new(seed);
    let mut angle = random.next_double() * PI * 2.0;
    let (mut in_circle, mut circle, mut spread) = (0, 0, 3);
    for i in 0..COUNT {
        let base = 4.0 * DISTANCE + DISTANCE * f64::from(circle) * 6.0;
        if base - DISTANCE * 1.25 > far {
            return false;
        }
        let dist = base + (random.next_double() - 0.5) * (DISTANCE * 2.5);
        let x = (angle.cos() * dist + 0.5).floor() as i32;
        let z = (angle.sin() * dist + 0.5).floor() as i32;
        if (x - chunk[0]).abs() <= reach && (z - chunk[1]).abs() <= reach {
            return true;
        }
        random.next_long();
        angle += PI * 2.0 / f64::from(spread);
        in_circle += 1;
        if in_circle == spread {
            circle += 1;
            in_circle = 0;
            spread += 2 * spread / (circle + 1);
            spread = spread.min(COUNT - i);
            angle += random.next_double() * PI * 2.0;
        }
    }
    false
}

/// Center column of End obsidian pillar `i` (radius 42).
pub fn pillar_center(i: usize) -> [i32; 2] {
    let angle = 2.0 * (-PI + (PI / 10.0) * i as f64);
    [(42.0 * angle.cos()).floor() as i32, (42.0 * angle.sin()).floor() as i32]
}

/// Permutation of End obsidian pillar sizes (0..=9) for a 16-bit pillar key.
pub fn pillar_sizes(key: i64) -> [u8; 10] {
    let mut sizes: [u8; 10] = std::array::from_fn(|i| i as u8);
    let mut random = JavaRandom::new(key);
    for i in (2..=10).rev() {
        let j = random.next_int(i as i32) as usize;
        sizes.swap(i - 1, j);
    }
    sizes
}

#[cfg(test)]
pub fn pillar_key(seed: i64) -> i64 {
    JavaRandom::new(seed).next_long() & 0xFFFF
}

/// Drops duplicate pillar reads and fills the 10th when 9 unique sizes are known.
pub fn complete_pillars(seen: &[Option<u8>; 10]) -> [Option<u8>; 10] {
    let mut out = *seen;
    for i in 0..10 {
        if let Some(s) = seen[i]
            && (s > 9 || seen.iter().enumerate().any(|(j, t)| j != i && *t == Some(s)))
        {
            out[i] = None;
        }
    }
    if out.iter().flatten().count() == 9
        && let Some(i) = out.iter().position(Option::is_none)
    {
        out[i] = (0..10u8).find(|s| !out.contains(&Some(*s)));
    }
    out
}

/// All 16-bit pillar keys matching `seen`.
pub fn pillar_keys(seen: &[Option<u8>; 10]) -> Vec<i64> {
    (0..0x10000)
        .filter(|&key| {
            let sizes = pillar_sizes(key);
            seen.iter().zip(sizes).all(|(s, size)| s.is_none_or(|s| s == size))
        })
        .collect()
}

/// Bits the clues must give, besides the pillars' 16, for one search to end in a handful of candidates.
pub const PILLAR_BITS_NEEDED: f64 = 22.0;
pub const LIFT_BITS_NEEDED: u32 = 12;
pub const LIFT_ALL_BITS_NEEDED: f64 = 35.0;
/// Pillars the search must have seen, of ten.
pub const PILLARS_SEEN_MIN: usize = 6;
/// Structure seeds one search hashes before it gives up and asks for more clues. Each costs 2^16 hashes.
const CANDIDATE_CAP: usize = 4096;

/// How a search will go, and how far the clues are from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub ready: bool,
    /// The End pillars carry the search (else the lifted low bits do).
    pub pillars: bool,
    pub progress: f32,
    /// Information the clues give, in bits.
    pub bits: f64,
    /// Pillars known, of ten (the tenth inferred from nine).
    pub seen: usize,
    /// Bits the pillar route wants with this many pillars.
    pub needed: f64,
    /// Low bits the lifted clues fix, of [`LIFT_BITS_NEEDED`].
    pub lifted: u32,
    /// How near each route is, 0 to 1.
    pub pillar_route: f32,
    pub lift_route: f32,
}

/// How many 16-bit pillar keys the seen pillars leave, on average.
fn keys_expected(seen: usize) -> f64 {
    let orders: f64 = (1..=(10 - seen.min(10)).max(1)).map(|n| n as f64).product();
    1.0 + 65536.0 * orders / 3_628_800.0
}

pub fn plan(pillars: &[Option<u8>; 10], clues: &[Clue]) -> Plan {
    let bits: f64 = clues.iter().map(Clue::bits).sum();
    let lifted: u32 = clues.iter().filter_map(Clue::lift).map(|(_, _, k)| 2 * k).sum();
    let seen = complete_pillars(pillars).iter().flatten().count();
    let needed = PILLAR_BITS_NEEDED + keys_expected(seen).log2();
    let by_pillars = seen >= PILLARS_SEEN_MIN && bits >= needed;
    let by_lifting = lifted >= LIFT_BITS_NEEDED && bits >= LIFT_ALL_BITS_NEEDED;
    let a = (seen as f64 / 10.0).min(1.0) * 0.4 + (bits / needed).min(1.0) * 0.6;
    let b =
        0.5 * (f64::from(lifted) / f64::from(LIFT_BITS_NEEDED)).min(1.0) + 0.5 * (bits / LIFT_ALL_BITS_NEEDED).min(1.0);
    let ready = by_pillars || by_lifting;
    let progress = if ready { 1.0 } else { a.max(b).min(0.99) as f32 };
    Plan {
        ready,
        pillars: by_pillars,
        progress,
        bits,
        seen,
        needed,
        lifted,
        pillar_route: a as f32,
        lift_route: b as f32,
    }
}

/// Whether the low 48 bits of `seed` match the clues, all but `tolerance` of them.
fn fits(clues: &[Clue], seed: i64, tolerance: u32) -> bool {
    let mut misses = 0;
    for clue in clues {
        if !clue.holds(seed) {
            misses += 1;
            if misses > tolerance {
                return false;
            }
        }
    }
    true
}

/// The clues cheapest per bit first, so a wrong seed fails early.
fn ordered(clues: &[Clue]) -> Vec<Clue> {
    let mut out = clues.to_vec();
    out.sort_by(|a, b| (a.cost() / a.bits().max(0.1)).total_cmp(&(b.cost() / b.bits().max(0.1))));
    out
}

/// The low 20 bits the lifted clues leave: a start's offsets' low bits come from the seed's low 20 bits alone.
fn lifted_lows(clues: &[Clue]) -> Vec<u64> {
    const LOW: u64 = 1 << 20;
    let mask20 = LOW - 1;
    let lifts: Vec<(i32, [i32; 2], u64, u64, u64)> = clues
        .iter()
        .filter_map(Clue::lift)
        .map(|(set, c, k)| {
            let g = set.sector(c);
            let mask = (1u64 << k) - 1;
            let (ox, oz) = (c[0] - g[0] * set.spacing, c[1] - g[1] * set.spacing);
            (set.salt, g, (ox as u64) & mask, (oz as u64) & mask, mask)
        })
        .collect();
    (0..LOW)
        .filter(|&low| {
            lifts.iter().all(|&(salt, g, lx, lz, mask)| {
                let state = (region_seed(low as i64, g[0], g[1], salt) as u64 ^ MULTIPLIER) & mask20;
                let s1 = state.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & mask20;
                let s2 = s1.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & mask20;
                (s1 >> 17) & mask == lx && (s2 >> 17) & mask == lz
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Seed(i64),
    NoSeed,
    TooMany,
    /// Stopped from outside before it knew.
    Cancelled,
}

/// Turns a structure seed (the low 48 bits) into the world seed the server's hash names.
pub trait SeedHash: Sync {
    fn resolve(&self, low: i64, hashed: i64) -> Option<i64>;
}

/// Any `seed -> hash` function, tried on every upper-bit choice (for tests and odd hashes).
impl<F: Fn(i64) -> i64 + Sync> SeedHash for F {
    fn resolve(&self, low: i64, hashed: i64) -> Option<i64> {
        world_seeds(low, hashed, self).into_iter().next()
    }
}

/// The server's own hash (`BiomeManager.obfuscateSeed`), on the fastest instructions the processor has.
pub struct Obfuscated;

impl SeedHash for Obfuscated {
    fn resolve(&self, low: i64, hashed: i64) -> Option<i64> {
        super::sha256::find_high(low as u64, hashed)
    }
}

/// Recover the full 64-bit world seed from End pillars + clues and `hashed` (`obfuscate_seed`).
///
/// The search runs on `threads` threads at a low priority, and stops at once when `cancel` is set. Every
/// structure seed it finds goes straight to `hash`, and the first one the hash names is the answer.
pub fn crack(
    pillars: &[Option<u8>; 10],
    clues: &[Clue],
    hashed: i64,
    hash: &dyn SeedHash,
    threads: usize,
    progress: &(dyn Fn(f32) + Sync),
    cancel: &AtomicBool,
) -> Outcome {
    use search::{Probe, Space, Step};
    use std::collections::HashSet;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    let plan = plan(pillars, clues);
    if !plan.ready {
        return Outcome::TooMany;
    }
    let clues = ordered(clues);
    let spaces: Vec<Space> = if plan.pillars {
        pillar_keys(&complete_pillars(pillars)).into_iter().map(|key| Space::Pillars { key: key as u64 }).collect()
    } else {
        vec![Space::Lifted { lows: lifted_lows(&clues) }]
    };
    let mut probes: Vec<Probe> = clues.iter().filter_map(Probe::of).collect();
    probes.sort_by(|a, b| a.narrowness().total_cmp(&b.narrowness()));
    let threads = threads.max(1);
    let passes = if clues.len() >= 3 { 2 } else { 1 };
    for tolerance in 0..passes {
        // Forgiving a wrong clue needs one more anchor than wrong clues, else the anchor may be the wrong one.
        let wanted = tolerance as usize + 1;
        let anchors: Vec<Probe> = match probes.len() {
            0 if tolerance == 0 => vec![Probe::Any],
            n if n >= wanted => probes[..wanted].to_vec(),
            _ => break,
        };
        let (base, span) =
            if passes == 1 { (0.0, 1.0) } else { (0.7 * f64::from(tolerance), if tolerance == 0 { 0.7 } else { 0.3 }) };
        let units: u64 = anchors.len() as u64 * spaces.iter().map(|s| s.len() as u64).sum::<u64>();
        let finished = AtomicU64::new(0);
        let (count, over) = (AtomicUsize::new(0), AtomicBool::new(false));
        let (seen, answer) = (Mutex::new(HashSet::new()), Mutex::new(None));
        let cap = if tolerance == 0 { CANDIDATE_CAP } else { CANDIDATE_CAP / 4 };
        let found = |low: i64| {
            if !seen.lock().unwrap_or_else(|e| e.into_inner()).insert(low) {
                return Step::Continue;
            }
            if count.fetch_add(1, Ordering::Relaxed) >= cap {
                over.store(true, Ordering::Relaxed);
                return Step::Stop;
            }
            match hash.resolve(low, hashed) {
                Some(seed) => {
                    *answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(seed);
                    Step::Stop
                }
                None => Step::Continue,
            }
        };
        'sweeps: for anchor in &anchors {
            for space in &spaces {
                let part = |lows: u64| {
                    let done = finished.fetch_add(lows, Ordering::Relaxed) + lows;
                    progress((base + span * 0.99 * done as f64 / units.max(1) as f64) as f32);
                };
                search::run(space, anchor, &clues, tolerance, threads, cancel, &part, &found);
                if answer.lock().unwrap_or_else(|e| e.into_inner()).is_some()
                    || over.load(Ordering::Relaxed)
                    || cancel.load(Ordering::Relaxed)
                {
                    break 'sweeps;
                }
            }
        }
        if let Some(seed) = *answer.lock().unwrap_or_else(|e| e.into_inner()) {
            return Outcome::Seed(seed);
        }
        if cancel.load(Ordering::Relaxed) {
            return Outcome::Cancelled;
        }
        if over.load(Ordering::Relaxed) {
            return if tolerance == 0 { Outcome::TooMany } else { Outcome::NoSeed };
        }
    }
    Outcome::NoSeed
}

/// Every world seed whose low 48 bits are `low` and whose hash is `hashed`.
pub fn world_seeds(low: i64, hashed: i64, hash: impl Fn(i64) -> i64) -> Vec<i64> {
    (0..0x10000i64).map(|high| (high << 48) | (low & MASK as i64)).filter(|&seed| hash(seed) == hashed).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(s: i64) -> i64 {
        s.wrapping_mul(0x9E37_79B9_7F4A_7C15u64 as i64).rotate_left(17)
    }

    fn pillars_of(seed: i64) -> [Option<u8>; 10] {
        pillar_sizes(pillar_key(seed)).map(Some)
    }

    fn mineshafts(seed: i64, from: [i32; 2], n: usize) -> Vec<Clue> {
        let mut out = Vec::new();
        'all: for dx in 0..200 {
            for dz in 0..200 {
                let c = Clue::Mineshaft([from[0] + dx, from[1] + dz]);
                if c.holds(seed) {
                    out.push(c);
                    if out.len() == n {
                        break 'all;
                    }
                }
            }
        }
        out
    }

    #[test]
    fn java_random_matches_java() {
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next(32), -1155484576);
        assert_eq!(JavaRandom::new(0).next_long(), -4962768465676381896);
        let mut r = JavaRandom::new(42);
        assert_eq!((r.next_int(10), r.next_int(10)), (0, 3));
        assert!((JavaRandom::new(0).next_double() - 0.730967787376657).abs() < 1e-15);
        let s: u64 = 0x1234_5678_9ABC;
        let stepped = s.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
        assert_eq!(step_back(stepped), s);
    }

    #[test]
    fn spreads_lift_only_where_bound_allows() {
        assert_eq!(DESERT_PYRAMIDS.lift_bits(), 3);
        assert_eq!(NETHER_COMPLEXES.lift_bits(), 0);
        assert_eq!(RUINED_PORTALS.lift_bits(), 0);
        assert_eq!(END_CITIES.lift_bits(), 0);
        let seed = 0x5EED_1234_ABCD;
        for set in [END_CITIES, MONUMENTS, IGLOOS, NETHER_COMPLEXES, RUINED_PORTALS] {
            for sector in [[0, 0], [-3, 7], [11, -20]] {
                let c = set.start(seed, sector);
                assert!(set.possible(c) && set.sector(c) == sector && set.starts_at(seed, c));
            }
        }
    }

    #[test]
    fn pillars_are_permutation_and_name_key() {
        let seed = -4172144997902289642;
        let key = pillar_key(seed);
        let sizes = pillar_sizes(key);
        let mut sorted = sizes;
        sorted.sort_unstable();
        assert_eq!(sorted, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert!(pillar_keys(&sizes.map(Some)).contains(&key));
        for i in 0..10 {
            let [x, z] = pillar_center(i);
            let r = ((x * x + z * z) as f64).sqrt();
            assert!((40.0..=43.0).contains(&r));
        }
    }

    #[test]
    fn gateways_open_in_shuffle_order() {
        let seed: i64 = 0x0123_4567_89AB;
        let mut order: Vec<u32> = (0..20).collect();
        let mut r = JavaRandom::new(seed);
        for i in (2..=20).rev() {
            let j = r.next_int(i as i32) as usize;
            order.swap(i - 1, j);
        }
        let first_three = (1 << order[19]) | (1 << order[18]) | (1 << order[17]);
        assert!(Clue::Gateways(first_three).holds(seed));
        assert!(Clue::Gateways(1 << order[19]).holds(seed));
        assert!(!Clue::Gateways(1 << order[0]).holds(seed));
        for i in 0..20 {
            let [x, z] = gateway_xz(i);
            let r = f64::from(x * x + z * z).sqrt();
            assert!((94.0..=97.0).contains(&r));
        }
    }

    #[test]
    fn strongholds_bastions_and_portals_hold() {
        let seed: i64 = 0x0000_7A3C_5E91_0B2D;
        let mut r = JavaRandom::new(seed);
        let angle = r.next_double() * PI * 2.0;
        let dist = 128.0 + (r.next_double() - 0.5) * 80.0;
        let first = [(angle.cos() * dist + 0.5).floor() as i32, (angle.sin() * dist + 0.5).floor() as i32];
        let near = [first[0] + 6, first[1] - 7];
        assert!(Clue::Stronghold { chunk: near, reach: STRONGHOLD_REACH_EYES }.holds(seed));
        assert!(!Clue::Stronghold { chunk: [-first[0], -first[1] + 300], reach: 3 }.holds(seed));
        let start = NETHER_COMPLEXES.start(seed, [0, 2]);
        let pick = JavaRandom::large_feature(seed, start[0], start[1]).next_int(5);
        let clue = Clue::bastion([start[0] - 3, start[1] - 5], [start[0] + 4, start[1] + 2]);
        assert_eq!(clue.holds(seed), pick >= 2);
        let p_start = RUINED_PORTALS.start(seed, [-2, 5]);
        let among = Clue::start_among(
            RUINED_PORTALS,
            vec![p_start, [p_start[0] + 1, p_start[1]], [p_start[0], p_start[1] - 1]],
        );
        assert!(among.holds(seed) && !among.holds(seed ^ 0x55));
    }

    #[test]
    fn nine_pillars_infer_tenth_and_doubles_dropped() {
        let sizes = pillar_sizes(pillar_key(0x7A3C_5E91_0B2D_4F68));
        let mut seen = sizes.map(Some);
        seen[4] = None;
        assert_eq!(complete_pillars(&seen), sizes.map(Some));
        let mut wrong = sizes.map(Some);
        wrong[2] = wrong[7];
        let done = complete_pillars(&wrong);
        assert_eq!((done[2], done[7], done.iter().flatten().count()), (None, None, 8));
    }

    #[test]
    fn cracks_from_pillars_nether_and_city() {
        let seed: i64 = 0x7A3C_5E91_0B2D_4F68;
        let low = seed & MASK as i64;
        let mut clues = vec![
            Clue::Start(NETHER_COMPLEXES, NETHER_COMPLEXES.start(low, [1, -2])),
            Clue::Start(NETHER_COMPLEXES, NETHER_COMPLEXES.start(low, [0, -2])),
            Clue::Start(END_CITIES, END_CITIES.start(low, [3, 1])),
        ];
        clues.extend(mineshafts(low, [-40, 10], 1));
        let mut pillars = pillars_of(seed);
        pillars[6] = None;
        assert!(plan(&pillars, &clues).ready);
        assert_eq!(
            crack(&pillars, &clues, hash(seed), &hash, 8, &|_| {}, &AtomicBool::new(false)),
            Outcome::Seed(seed)
        );
    }

    #[test]
    fn cracks_from_temples_and_forgives_one_wrong_clue() {
        let seed: i64 = 0x1F2E_3D4C_5B6A_7988;
        let low = seed & MASK as i64;
        let mut clues = vec![
            Clue::Start(IGLOOS, IGLOOS.start(low, [0, -2])),
            Clue::Start(SWAMP_HUTS, SWAMP_HUTS.start(low, [-3, 0])),
            Clue::Start(JUNGLE_TEMPLES, JUNGLE_TEMPLES.start(low, [1, 1])),
            Clue::Start(JUNGLE_TEMPLES, JUNGLE_TEMPLES.start(low, [-1, 2])),
            Clue::Start(DESERT_PYRAMIDS, DESERT_PYRAMIDS.start(low, [1, -1])),
            Clue::Start(MONUMENTS, MONUMENTS.start(low, [2, 0])),
            Clue::Start(NETHER_COMPLEXES, NETHER_COMPLEXES.start(low, [-1, 1])),
        ];
        clues.extend(mineshafts(low, [5, 5], 1));
        assert!(plan(&[None; 10], &clues).ready);
        assert_eq!(
            crack(&[None; 10], &clues, hash(seed), &hash, 8, &|_| {}, &AtomicBool::new(false)),
            Outcome::Seed(seed)
        );
        let wrong = NETHER_COMPLEXES.start(low, [4, 4]);
        clues.push(Clue::Start(NETHER_COMPLEXES, [wrong[0] + 1, wrong[1]]));
        clues.extend(mineshafts(low, [-70, 30], 1));
        assert_eq!(
            crack(&[None; 10], &clues, hash(seed), &hash, 8, &|_| {}, &AtomicBool::new(false)),
            Outcome::Seed(seed)
        );
    }

    #[test]
    fn cracks_from_five_temples() {
        let seed: i64 = -0x3D1F_6A20_58C4_9B07;
        let low = seed & MASK as i64;
        let sets = [DESERT_PYRAMIDS, JUNGLE_TEMPLES, SWAMP_HUTS, DESERT_PYRAMIDS, SWAMP_HUTS];
        let sectors = [[0, 0], [-2, 0], [2, -1], [0, -2], [1, 1]];
        let clues: Vec<Clue> = sets.iter().zip(sectors).map(|(&set, s)| Clue::Start(set, set.start(low, s))).collect();
        assert_eq!(
            crack(&[None; 10], &clues, hash(seed), &hash, 8, &|_| {}, &AtomicBool::new(false)),
            Outcome::Seed(seed)
        );
    }

    /// `cargo test -p mors-core speed_report -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn speed_report() {
        let time = |name: &str, f: &dyn Fn() -> Outcome| {
            let t = std::time::Instant::now();
            let out = f();
            println!("{name}: {:?} in {:.2?}", out, t.elapsed());
        };
        let seed: i64 = 0x7A3C_5E91_0B2D_4F68;
        let low = seed & MASK as i64;
        let mut clues = vec![
            Clue::Start(NETHER_COMPLEXES, NETHER_COMPLEXES.start(low, [1, -2])),
            Clue::Start(NETHER_COMPLEXES, NETHER_COMPLEXES.start(low, [0, -2])),
            Clue::Start(END_CITIES, END_CITIES.start(low, [3, 1])),
        ];
        clues.extend(mineshafts(low, [-40, 10], 1));
        let pillars = pillars_of(seed);
        for threads in [1, 4] {
            time(&format!("pillars + fortresses, {threads} threads"), &|| {
                crack(&pillars, &clues, hash(seed), &hash, threads, &|_| {}, &AtomicBool::new(false))
            });
        }
        let tri = [
            Clue::Start(END_CITIES, END_CITIES.start(low, [3, 1])),
            Clue::Start(END_CITIES, END_CITIES.start(low, [-4, 2])),
            Clue::Start(END_CITIES, END_CITIES.start(low, [5, -3])),
            Clue::Start(END_CITIES, END_CITIES.start(low, [-2, -6])),
            Clue::Start(END_CITIES, END_CITIES.start(low, [7, 7])),
        ];
        time("pillars + five end cities (no non-triangular anchor), 4 threads", &|| {
            crack(&pillars, &tri, hash(seed), &hash, 4, &|_| {}, &AtomicBool::new(false))
        });
        let seed: i64 = -0x3D1F_6A20_58C4_9B07;
        let low = seed & MASK as i64;
        let sets = [DESERT_PYRAMIDS, JUNGLE_TEMPLES, SWAMP_HUTS, DESERT_PYRAMIDS, SWAMP_HUTS];
        let sectors = [[0, 0], [-2, 0], [2, -1], [0, -2], [1, 1]];
        let temples: Vec<Clue> =
            sets.iter().zip(sectors).map(|(&set, s)| Clue::Start(set, set.start(low, s))).collect();
        time("five temples, 4 threads", &|| {
            crack(&[None; 10], &temples, hash(seed), &hash, 4, &|_| {}, &AtomicBool::new(false))
        });
    }
}
