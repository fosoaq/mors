//! The structure-seed search: which 48-bit seeds can explain the clues.
//!
//! A seed is walked as `low | (high << w)`: the low `w` bits come from a list (the 2^16 ones the End
//! pillars leave, or the few the lifted clues leave) and the top `48 - w` bits are free. One *anchor* clue
//! (a structure start or the End gateways) is turned into arithmetic: for a fixed low part the LCG
//! states after each draw are an affine function of the free bits, so the free values that make the
//! anchor's first draw come out right form an arithmetic progression. Only those are visited (one in
//! 23 for a fortress), and the anchor's second draw is checked with a multiplication and a fast
//! modulo. What is left goes through [`super::fits`], which stays the judge of every candidate: the
//! anchor only decides which seeds are looked at, never which are accepted, so a mistake here can cost
//! time but cannot make a wrong seed pass.

use super::{ADDEND, Clue, MASK, MULTIPLIER, Spread, fits, region_seed, step_back};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// `next(31)` is the top 31 bits of the 48-bit state.
const DRAW_SHIFT: u32 = 17;
/// Most draws a probe looks at (the gateways' shuffle).
const MAX_DRAWS: usize = 20;
/// A draw at or above `2^31 - bound + 1` may be rejected by `nextInt`, shifting every later draw.
const fn edge(bound: u32) -> u32 {
    (1u32 << 31) - bound
}

/// `a % d` for a fixed `d` without a division (Lemire's fastmod; exact for every 32-bit `a`).
#[derive(Clone, Copy, Debug)]
pub(super) struct FastMod {
    m: u64,
    d: u32,
}

impl FastMod {
    fn new(d: u32) -> Self {
        Self { m: u64::MAX / u64::from(d) + 1, d }
    }

    #[inline(always)]
    fn rem(self, a: u32) -> u32 {
        let low = self.m.wrapping_mul(u64::from(a));
        ((u128::from(low) * u128::from(self.d)) >> 64) as u32
    }
}

/// `nextInt(bound)` from one `next(31)` draw; `None` when the draw is in the range `nextInt` may reject.
fn int_of(v: u32, bound: u32) -> Option<u32> {
    if bound & (bound - 1) == 0 {
        return Some(((u64::from(bound) * u64::from(v)) >> 31) as u32);
    }
    (v <= edge(bound)).then(|| v % bound)
}

/// What a search is built on: a clue whose first draws are a plain function of the seed.
#[derive(Clone, Copy, Debug)]
pub(super) enum Probe {
    /// A structure start: two (four for the triangular sets) `nextInt(limit)` draws, after the region seed.
    Offsets { add: u64, limit: u32, fm: FastMod, tri: bool, sx: u32, sz: u32 },
    /// The open End gateways: the shuffle's draws.
    Gateways { mask: u32 },
    /// No anchor: every free value is a candidate.
    Any,
}

impl Probe {
    pub(super) fn of(clue: &Clue) -> Option<Self> {
        match clue {
            Clue::Start(set, c) => Some(Self::offsets(*set, *c)),
            Clue::Gateways(mask) if (1..20).contains(&mask.count_ones()) => Some(Self::Gateways { mask: *mask }),
            _ => None,
        }
    }

    fn offsets(set: Spread, c: [i32; 2]) -> Self {
        let g = set.sector(c);
        let (ox, oz) = (c[0] - g[0] * set.spacing, c[1] - g[1] * set.spacing);
        let limit = set.limit() as u32;
        // A start that cannot be at this offset is a clue that never holds: no seed is looked at for it.
        let fits = |o: i32| (0..set.limit()).contains(&o);
        let (sx, sz) = if fits(ox) && fits(oz) { (ox as u32, oz as u32) } else { (u32::MAX, u32::MAX) };
        Self::Offsets {
            add: region_seed(0, g[0], g[1], set.salt) as u64 & MASK,
            limit,
            fm: FastMod::new(limit),
            tri: set.triangular,
            sx,
            sz,
        }
    }

    /// The share of free values whose first draw is right: the smaller, the better an anchor.
    pub(super) fn narrowness(&self) -> f64 {
        let (modulus, allowed) = self.first();
        f64::from(allowed.count_ones()) / f64::from(modulus)
    }

    fn add(&self) -> u64 {
        match self {
            Self::Offsets { add, .. } => *add,
            _ => 0,
        }
    }

    fn draws(&self) -> usize {
        match self {
            Self::Offsets { tri: false, .. } => 2,
            Self::Offsets { tri: true, .. } => 4,
            Self::Gateways { mask } => mask.count_ones() as usize,
            Self::Any => 1,
        }
    }

    /// The modulus of the first draw and the residues it may have.
    fn first(&self) -> (u32, u32) {
        match self {
            Self::Offsets { limit, tri: false, sx, .. } => (*limit, 1u32.checked_shl(*sx).unwrap_or(0)),
            Self::Offsets { limit, tri: true, sx, .. } => {
                let mut allowed = 0;
                for a in 0..*limit {
                    if (0..*limit).any(|b| (a + b) >> 1 == *sx) {
                        allowed |= 1 << a;
                    }
                }
                (*limit, allowed)
            }
            Self::Gateways { mask } => (20, *mask),
            Self::Any => (1, 1),
        }
    }

    /// Whether the seed behind `d` can satisfy the clue. `true` also when a draw is in the
    /// rejection range, where the later draws cannot be told.
    #[inline(always)]
    fn check(&self, d: &mut Draws<'_>) -> bool {
        match self {
            Self::Offsets { limit, fm, tri, sx, sz, .. } => {
                let next = |d: &mut Draws<'_>| {
                    let v = d.get();
                    d.advance();
                    (v <= edge(*limit)).then(|| fm.rem(v))
                };
                if *tri {
                    let (Some(a), Some(b)) = (next(d), next(d)) else { return true };
                    if (a + b) >> 1 != *sx {
                        return false;
                    }
                    let (Some(c), Some(e)) = (next(d), next(d)) else { return true };
                    (c + e) >> 1 == *sz
                } else {
                    let Some(x) = next(d) else { return true };
                    if x != *sx {
                        return false;
                    }
                    next(d).is_none_or(|z| z == *sz)
                }
            }
            Self::Gateways { mask } => {
                let mut order: [u8; 20] = std::array::from_fn(|i| i as u8);
                for step in 0..mask.count_ones() as usize {
                    let i = 20 - step;
                    let v = d.get();
                    d.advance();
                    let Some(j) = int_of(v, i as u32) else { return true };
                    order.swap(i - 1, j as usize);
                    if mask & (1 << order[i - 1]) == 0 {
                        return false;
                    }
                }
                true
            }
            Self::Any => true,
        }
    }
}

/// What depends on how the seed is split.
#[derive(Clone, Copy, Debug)]
pub(super) struct Env {
    /// Bits of the seed the list gives.
    pub w: u32,
    n: u32,
    nmask: u64,
    lowmask: u64,
    shift: u32,
    /// The top bits of the multiplier XORed into the state at seeding.
    m_top: u64,
    /// The multiplier's inverse modulo 2^64.
    m_inv: u64,
}

impl Env {
    pub(super) fn new(w: u32) -> Self {
        assert!((DRAW_SHIFT..=35).contains(&w));
        let n = 48 - w;
        let nmask = (1u64 << n) - 1;
        let mut inv = MULTIPLIER;
        for _ in 0..6 {
            inv = inv.wrapping_mul(2u64.wrapping_sub(MULTIPLIER.wrapping_mul(inv)));
        }
        Self {
            w,
            n,
            nmask,
            lowmask: (1u64 << w) - 1,
            shift: w - DRAW_SHIFT,
            m_top: (MULTIPLIER >> w) & nmask,
            m_inv: inv,
        }
    }

    fn total(&self) -> u64 {
        1 << self.n
    }
}

/// One low part with the LCG states its draws start from.
struct Low {
    /// The top `n` bits of the state after draw `j` (`j` from 1), before the free bits' part.
    k: [u64; MAX_DRAWS + 2],
    /// Bits `17..w` of that state: the low part of the draw.
    f: [u64; MAX_DRAWS + 2],
    /// The top bits of the region seed for the free bits zero.
    top: u64,
    b: u64,
}

impl Low {
    fn new(env: &Env, probe: &Probe, b: u64) -> Self {
        let r0 = b.wrapping_add(probe.add()) & MASK;
        let mut p = (r0 ^ MULTIPLIER) & env.lowmask;
        let mut low = Self { k: [0; MAX_DRAWS + 2], f: [0; MAX_DRAWS + 2], top: r0 >> env.w, b };
        for j in 1..=probe.draws().min(MAX_DRAWS) + 1 {
            p = p.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
            low.k[j] = p >> env.w;
            low.f[j] = (p & env.lowmask) >> DRAW_SHIFT;
        }
        low
    }

    /// The seed whose first draw has the top bits `t1`.
    fn seed(&self, env: &Env, t1: u64) -> u64 {
        let t = t1.wrapping_sub(self.k[1]).wrapping_mul(env.m_inv) & env.nmask;
        let h = (t ^ env.m_top).wrapping_sub(self.top) & env.nmask;
        self.b | (h << env.w)
    }
}

/// The draws of one candidate, in order.
struct Draws<'a> {
    low: &'a Low,
    env: &'a Env,
    t: u64,
    j: usize,
}

impl Draws<'_> {
    #[inline(always)]
    fn get(&self) -> u32 {
        ((self.t << self.env.shift) | self.low.f[self.j]) as u32
    }

    #[inline(always)]
    fn advance(&mut self) {
        let j = self.j;
        self.t = self.low.k[j + 1].wrapping_add(self.t.wrapping_sub(self.low.k[j]).wrapping_mul(MULTIPLIER))
            & self.env.nmask;
        self.j += 1;
    }
}

/// Every seed `b | (h << w)` the probe does not rule out, handed to `out` (which says when to stop).
pub(super) fn candidates(env: &Env, probe: &Probe, b: u64, cancel: &AtomicBool, out: &mut dyn FnMut(u64) -> bool) {
    let low = Low::new(env, probe, b);
    let (l1, allowed) = probe.first();
    let total = env.total();
    // Free values at or above this may have their first draw rejected: they are all passed on.
    let rejected_from = (u64::from(edge(l1.max(2))) >> env.shift).min(total);
    let step = u64::from(l1);
    let fast = match probe {
        Probe::Offsets { fm, tri: false, sz, limit, .. } => Some((*fm, *sz, edge(*limit))),
        _ => None,
    };
    for r in 0..l1 {
        if allowed >> ((((u64::from(r) << env.shift) + low.f[1]) % step) as u32) & 1 == 0 {
            continue;
        }
        let mut t1 = u64::from(r);
        if let Some((fm, sz, rejected)) = fast {
            // The second draw moves by a fixed amount each step.
            let add = step.wrapping_mul(MULTIPLIER) & env.nmask;
            let mut t2 = low.k[2].wrapping_add(t1.wrapping_sub(low.k[1]).wrapping_mul(MULTIPLIER)) & env.nmask;
            while t1 < rejected_from {
                let block_end = (t1 + (step << 20)).min(rejected_from);
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                while t1 < block_end {
                    let v = ((t2 << env.shift) | low.f[2]) as u32;
                    if v > rejected || fm.rem(v) == sz {
                        if !out(low.seed(env, t1)) {
                            return;
                        }
                    }
                    t1 += step;
                    t2 = t2.wrapping_add(add) & env.nmask;
                }
            }
        } else {
            while t1 < rejected_from {
                let block_end = (t1 + (step << 18)).min(rejected_from);
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                while t1 < block_end {
                    let mut d = Draws { low: &low, env, t: t1, j: 1 };
                    if probe.check(&mut d) && !out(low.seed(env, t1)) {
                        return;
                    }
                    t1 += step;
                }
            }
        }
    }
    for t1 in rejected_from..total {
        if !out(low.seed(env, t1)) {
            return;
        }
    }
}

/// The low parts a search walks.
pub(super) enum Space {
    /// The seeds a 16-bit pillar key allows: the low 32 bits are found from the key, 2^16 of them.
    Pillars { key: u64 },
    /// A list of low 20 bits.
    Lifted { lows: Vec<u64> },
}

impl Space {
    pub(super) fn env(&self) -> Env {
        Env::new(match self {
            Self::Pillars { .. } => 32,
            Self::Lifted { .. } => 20,
        })
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Self::Pillars { .. } => 1 << 16,
            Self::Lifted { lows } => lows.len(),
        }
    }

    fn low(&self, i: usize) -> u64 {
        match self {
            Self::Pillars { key } => {
                let state = ((key & 0xFFFF) << 16) | i as u64;
                (step_back(step_back(state)) ^ MULTIPLIER) & 0xFFFF_FFFF
            }
            Self::Lifted { lows } => lows[i],
        }
    }

    /// Lows handed to a thread at a time.
    fn chunk(&self) -> usize {
        match self {
            Self::Pillars { .. } => 256,
            Self::Lifted { .. } => 1,
        }
    }
}

/// What to do after a seed was offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Continue,
    Stop,
}

/// Walks `space` with `probe` on `threads` threads: every candidate that explains the clues (all but
/// `tolerance` of them) is given to `found`. Returns whether it ran to the end (not stopped, not cancelled).
#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    space: &Space,
    probe: &Probe,
    clues: &[Clue],
    tolerance: u32,
    threads: usize,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64) + Sync),
    found: &(dyn Fn(i64) -> Step + Sync),
) -> bool {
    let env = space.env();
    let stop = AtomicBool::new(false);
    let next = AtomicU64::new(0);
    let (len, chunk) = (space.len() as u64, space.chunk() as u64);
    let work = || {
        super::nice::lower();
        loop {
            let from = next.fetch_add(chunk, Ordering::Relaxed);
            if from >= len || stop.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed) {
                return;
            }
            let to = (from + chunk).min(len);
            for i in from..to {
                let mut out = |seed: u64| {
                    let seed = seed as i64;
                    if fits(clues, seed, tolerance) && found(seed) == Step::Stop {
                        stop.store(true, Ordering::Relaxed);
                    }
                    !stop.load(Ordering::Relaxed)
                };
                candidates(&env, probe, space.low(i as usize), cancel, &mut out);
                if stop.load(Ordering::Relaxed) {
                    return;
                }
            }
            progress(to - from);
        }
    };
    if threads <= 1 {
        work();
    } else {
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(work);
            }
        });
    }
    !stop.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::super::{
        DESERT_PYRAMIDS, END_CITIES, JavaRandom, MONUMENTS, NETHER_COMPLEXES, RUINED_PORTALS, SWAMP_HUTS,
    };
    use super::*;
    use std::collections::BTreeSet;

    fn enumerate(env: &Env, probe: &Probe, b: u64) -> BTreeSet<u64> {
        let mut out = BTreeSet::new();
        candidates(env, probe, b, &AtomicBool::new(false), &mut |s| {
            out.insert(s);
            true
        });
        out
    }

    /// The gateways' mask when the first `k` of the shuffle are open.
    fn open_gateways(seed: i64, k: usize) -> u32 {
        let mut order: Vec<u32> = (0..20).collect();
        let mut r = JavaRandom::new(seed);
        for i in (2..=20).rev() {
            let j = r.next_int(i as i32) as usize;
            order.swap(i - 1, j);
        }
        (0..k).map(|i| 1 << order[19 - i]).sum()
    }

    fn clues_of(seed: i64) -> Vec<Clue> {
        vec![
            Clue::Start(NETHER_COMPLEXES, NETHER_COMPLEXES.start(seed, [3, -2])),
            Clue::Start(DESERT_PYRAMIDS, DESERT_PYRAMIDS.start(seed, [-5, 4])),
            Clue::Start(SWAMP_HUTS, SWAMP_HUTS.start(seed, [1, 1])),
            Clue::Start(RUINED_PORTALS, RUINED_PORTALS.start(seed, [0, -7])),
            Clue::Start(MONUMENTS, MONUMENTS.start(seed, [2, 2])),
            Clue::Start(END_CITIES, END_CITIES.start(seed, [-3, 5])),
            Clue::Gateways(open_gateways(seed, 1)),
            Clue::Gateways(open_gateways(seed, 2)),
            Clue::Gateways(open_gateways(seed, 3)),
        ]
    }

    #[test]
    fn an_anchor_visits_exactly_the_seeds_it_allows() {
        for base in [0x5EED_1234_ABCDu64, 0x7A3C_5E91_0B2D, 0x0000_FFFF_0001] {
            for w in [32, 28] {
                let env = Env::new(w);
                let b = base & ((1 << w) - 1);
                for clue in clues_of(base as i64) {
                    let probe = Probe::of(&clue).unwrap();
                    let got = enumerate(&env, &probe, b);
                    let want: BTreeSet<u64> =
                        (0..env.total()).map(|h| b | (h << w)).filter(|&s| clue.holds(s as i64)).collect();
                    assert!(want.contains(&base), "{clue:?}");
                    assert!(
                        got.is_superset(&want),
                        "{clue:?} w={w}: {} of {} found",
                        got.intersection(&want).count(),
                        want.len()
                    );
                    assert!(got.len() <= want.len() + 8, "{clue:?} w={w}: {} visited for {}", got.len(), want.len());
                }
            }
        }
    }

    #[test]
    fn the_lifted_split_finds_the_seed_too() {
        let base = 0x5EED_1234_ABCDu64;
        let env = Env::new(20);
        for clue in clues_of(base as i64).into_iter().take(4) {
            let probe = Probe::of(&clue).unwrap();
            let (mut seen, mut visited) = (false, 0u64);
            candidates(&env, &probe, base & 0xF_FFFF, &AtomicBool::new(false), &mut |s| {
                seen |= s == base;
                visited += 1;
                true
            });
            assert!(seen, "{clue:?}");
            // A third of 2^28 at the very most (the 24-wide sets keep one residue in three).
            assert!(visited <= (1 << 28) / 2, "{clue:?}: {visited}");
        }
    }

    #[test]
    fn a_start_that_cannot_be_there_visits_nothing() {
        let clue = Clue::Start(NETHER_COMPLEXES, [NETHER_COMPLEXES.limit() + 1, 0]);
        let probe = Probe::of(&clue).unwrap();
        assert!(enumerate(&Env::new(32), &probe, 0x1234_5678).len() < 8);
    }

    #[test]
    fn pillar_lows_do_not_depend_on_the_top_bits() {
        let key = 0xBEEFu64;
        let space = Space::Pillars { key };
        for lo in [0u64, 1, 0xFFFF, 0x1234, 0xA5A5] {
            for hi in [0u64, 1, 0x7FFF, 0xFFFF] {
                let state = (hi << 32) | (key << 16) | lo;
                let seed = (step_back(step_back(state)) ^ MULTIPLIER) & MASK;
                assert_eq!(space.low(lo as usize), seed & 0xFFFF_FFFF);
            }
        }
    }

    #[test]
    fn fastmod_is_exact() {
        for d in [9u32, 20, 23, 24, 25, 27, 19] {
            let fm = FastMod::new(d);
            for a in (0..1u32 << 31).step_by(104_729).chain([0, 1, (1 << 31) - 1, 1 << 30]) {
                assert_eq!(fm.rem(a), a % d);
            }
        }
    }
}
