//! Enchant Reveal: cracks the player's enchanting XP seed from bookshelf/level offers and
//! displays all predicted enchantments next to the Enchanting Table UI, with optional click
//! guard and `auto_probe` (automatically cycles inventory items through slot 0 to crack the
//! XP seed rapidly and puts your original item back).

use crate::module::{Category, Info};
use crate::setting::Setting;

pub const ID: &str = "enchant_reveal";
pub const MAX_SHOWN_SEEDS: usize = 64;

pub fn info() -> Info {
    Info::new(
        ID,
        "Enchant Reveal",
        Category::Render,
        "Reveals full Enchanting Table outcomes by cracking your XP seed; can auto-probe items until exact.",
    )
    .alias("enchant")
    .alias("enchant_cracker")
    .safe()
    .setting(
        Setting::bool("guard", "Lock unsure clicks", true)
            .help("Prevent enchanting until the XP seed is uniquely cracked."),
    )
    .setting(Setting::bool("auto_probe", "Auto probe inventory", true).help(
        "When the XP seed is unknown, quickly cycles enchantable inventory items in slot 0 and restores your item.",
    ))
    .setting(
        Setting::int("probe_delay", "Probe delay", 2, 1, 10)
            .unit(" ticks")
            .shown_when("auto_probe", &["on"])
            .help("Ticks to wait after swapping an item so offers update before the next probe."),
    )
    .setting(Setting::bool("show_all", "Show all enchants", true))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProbePhase {
    Idle,
    Cycling {
        original_at_slot: usize,
        pending_slots: Vec<usize>,
        cooldown: u32,
        anchor_signature: (i32, [i32; 3], [i32; 3]),
    },
    Restoring {
        original_at_slot: usize,
    },
}

impl Default for ProbePhase {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Default)]
pub struct State {
    pub server_seed: Option<i32>,
    pub probe: ProbePhase,
    pub probed_for_low: Option<i32>,
}

pub fn low(seed: i32) -> i32 {
    (seed as i16) as i32
}

pub fn join(hi: u16, low_s16: i32) -> i32 {
    ((u32::from(hi) << 16) | (low_s16 as u32 & 0xFFFF)) as i32
}

pub fn locks(guard: bool, current: bool, seeds: usize, certain: bool) -> bool {
    guard && (!current || (seeds != 1 && !certain))
}

#[derive(Clone, Debug)]
pub struct Tracker<O: PartialEq> {
    low: Option<i32>,
    candidates: Vec<i32>,
    last_offer: Option<O>,
    stable_ticks: u32,
}

impl<O: PartialEq> Default for Tracker<O> {
    fn default() -> Self {
        Self { low: None, candidates: Vec::new(), last_offer: None, stable_ticks: 0 }
    }
}

impl<O: PartialEq> Tracker<O> {
    pub fn seeds(&self) -> &[i32] {
        &self.candidates
    }

    pub fn certain(&self) -> bool {
        self.candidates.len() == 1
    }

    pub fn forget_offers(&mut self) {
        self.last_offer = None;
        self.stable_ticks = 0;
    }

    pub fn clear(&mut self, low_bits: i32) {
        self.low = Some(low_bits);
        self.candidates.clear();
    }

    /// Requires two consecutive identical ticks before accepting offers from the table.
    pub fn settle(&mut self, offer: O) -> bool {
        if self.last_offer.as_ref() == Some(&offer) {
            self.stable_ticks += 1;
            self.stable_ticks == 2
        } else {
            self.last_offer = Some(offer);
            self.stable_ticks = 0;
            false
        }
    }

    fn init(&mut self, low_bits: i32, known: &[i32]) {
        if self.low != Some(low_bits) || self.candidates.is_empty() {
            self.low = Some(low_bits);
            self.candidates = (0..=u16::MAX).map(|hi| join(hi, low_bits)).collect();
        }
        if let Some(&exact) = known.iter().find(|&&k| low(k) == low_bits) {
            self.candidates = vec![exact];
        }
    }

    pub fn take(&mut self, low_bits: i32, known: &[i32], mut matches: impl FnMut(i32) -> bool) {
        self.init(low_bits, known);
        let prev = self.candidates.clone();
        self.candidates.retain(|&s| matches(s));
        if self.candidates.is_empty() && !prev.is_empty() && known.iter().all(|&k| low(k) != low_bits) {
            // Re-scan all 65,536 upper-bit seeds cleanly if server seed rolled.
            self.candidates = (0..=u16::MAX).map(|hi| join(hi, low_bits)).filter(|&s| matches(s)).collect();
        }
    }

    pub fn try_take(&mut self, low_bits: i32, known: &[i32], mut matches: impl FnMut(i32) -> bool) -> bool {
        self.init(low_bits, known);
        let next: Vec<i32> = self.candidates.iter().copied().filter(|&s| matches(s)).collect();
        if next.is_empty() {
            return false;
        }
        self.candidates = next;
        true
    }
}

/// Picks the probe index that minimizes worst-case remaining seeds (tie-broken by expected remaining).
pub fn best_probe<O: PartialEq>(probes: &[Vec<O>]) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize, usize)> = None;
    for (i, outcomes) in probes.iter().enumerate() {
        let mut groups: Vec<(&O, usize)> = Vec::new();
        for o in outcomes {
            match groups.iter_mut().find(|(x, _)| *x == o) {
                Some((_, n)) => *n += 1,
                None => groups.push((o, 1)),
            }
        }
        if groups.len() < 2 {
            continue;
        }
        let worst = groups.iter().map(|&(_, n)| n).max().unwrap_or(0);
        let spread = groups.iter().map(|&(_, n)| n * n).sum();
        if best.is_none_or(|(_, w, sp)| (worst, spread) < (w, sp)) {
            best = Some((i, worst, spread));
        }
    }
    best.map(|(i, w, _)| (i, w))
}

pub fn summarize<T: Clone + Eq>(per_seed: &[Vec<T>]) -> Vec<(T, usize)> {
    let mut counts: Vec<(T, usize)> = Vec::new();
    for list in per_seed {
        for item in list {
            match counts.iter_mut().find(|(x, _)| x == item) {
                Some((_, n)) => *n += 1,
                None => counts.push((item.clone(), 1)),
            }
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_and_low_round_trip() {
        for seed in [0, 1, -1, 0x1234_5678, i32::MIN, i32::MAX, -123_456_789] {
            assert_eq!(join((seed as u32 >> 16) as u16, low(seed)), seed);
        }
    }

    #[test]
    fn tracker_narrows_and_honors_known_seed() {
        let secret = 0x2bad_1337_u32 as i32;
        let mut t: Tracker<u8> = Tracker::default();
        let other = join(7, low(secret));
        t.take(low(secret), &[], |s| s == secret || s == other);
        assert_eq!(t.seeds(), &[other, secret]);
        assert!(!t.certain());
        t.take(low(secret), &[], |s| s == secret);
        assert!(t.certain());
        t.take(low(secret), &[other, secret], |_| true);
        assert_eq!(t.seeds(), &[other]);
    }

    #[test]
    fn best_probe_and_guard_work() {
        let probes = vec![vec![0, 0, 0, 0], vec![1, 1, 2, 2], vec![1, 2, 3, 4]];
        assert_eq!(best_probe(&probes), Some((2, 1)));
        assert!(locks(true, true, 4, false));
        assert!(!locks(true, true, 1, false));
        assert!(!locks(false, true, 4, false));
    }
}
