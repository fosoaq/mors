//! Crystal Aura: end crystals placed next to the nearest enemy and blown up at once (place/break
//! ranges and delays, minimum damage, maximum self damage, anti suicide, auto switch, rotate,
//! target range, players or mobs).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "crystal_aura";

pub fn info() -> Info {
    Info::new(ID, "Crystal Aura", Category::Combat, "Places and blows up end crystals at your enemies.")
        .setting(Setting::float("target_range", "Target range", 10.0, 3.0, 16.0, 0.5).unit(" m"))
        .setting(Setting::float("place_range", "Place range", 4.5, 1.0, 6.0, 0.1).unit(" m"))
        .setting(Setting::float("break_range", "Break range", 4.5, 1.0, 6.0, 0.1).unit(" m"))
        .setting(
            Setting::float("min_damage", "Minimum damage", 6.0, 0.0, 36.0, 0.5)
                .help("Done to the target, in half hearts."),
        )
        .setting(Setting::float("max_self", "Maximum self damage", 8.0, 0.0, 36.0, 0.5))
        .setting(Setting::bool("anti_suicide", "Anti suicide", true).help("Never a crystal that would kill you."))
        .setting(Setting::int("place_delay", "Place delay", 2, 0, 20).unit(" ticks"))
        .setting(Setting::int("break_delay", "Break delay", 1, 0, 20).unit(" ticks"))
        .setting(Setting::bool("auto_switch", "Auto switch", true).help("Takes the crystals from the hotbar."))
        .setting(Setting::bool("rotate", "Rotate", true).help("The server is told a look at each crystal (silent)."))
        .setting(Setting::bool("players", "Players", true).group("Targets"))
        .setting(Setting::bool("mobs", "Hostile mobs", false).group("Targets"))
        .setting(Setting::bool("pause_eat", "Pause while eating", true))
}

/// An end crystal's explosion power.
pub const POWER: f64 = 6.0;

/// `ServerExplosion`'s damage to an entity at `distance` (from its feet to the centre) with
/// `exposure` (0..=1, the share of its box the blast sees), on normal difficulty, before armor.
pub fn raw_damage(distance: f64, exposure: f64) -> f64 {
    let reach = POWER * 2.0;
    if distance > reach {
        return 0.0;
    }
    let d = (1.0 - distance / reach) * exposure;
    ((d * d + d) / 2.0 * 7.0 * reach + 1.0).floor()
}

/// `CombatRules.getDamageAfterAbsorb` then the blast protection EPF (2 a level, protection 1 a
/// level, at most 20).
pub fn after_armor(damage: f64, armor: f64, toughness: f64, epf: f64) -> f64 {
    let f = 2.0 + toughness / 4.0;
    let g = (armor - damage / f).clamp(armor * 0.2, 20.0);
    let d = damage * (1.0 - g / 25.0);
    d * (1.0 - epf.min(20.0) / 25.0)
}

/// A spot to place a crystal on and what it would do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub block: [i32; 3],
    pub target: f64,
    pub own: f64,
}

/// The best spot: the most damage to the target that passes the limits (`health` is the
/// player's health plus absorption, for anti suicide).
pub fn best(spots: &[Spot], min_damage: f64, max_self: f64, anti_suicide: bool, health: f64) -> Option<Spot> {
    spots
        .iter()
        .copied()
        .filter(|s| s.target >= min_damage && s.own <= max_self && !(anti_suicide && s.own >= health))
        .max_by(|a, b| (a.target - a.own * 0.5).total_cmp(&(b.target - b.own * 0.5)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage() {
        // Point blank, fully exposed: (2/2 * 7 * 12 + 1) = 85.
        assert_eq!(raw_damage(0.0, 1.0), 85.0);
        assert_eq!(raw_damage(12.5, 1.0), 0.0);
        assert!(raw_damage(3.0, 1.0) > raw_damage(6.0, 1.0));
        // Full diamond (20 armor, 8 toughness): 20 - 40 / 4 = 10 points, 40 × 0.6 = 24.
        let d = after_armor(40.0, 20.0, 8.0, 0.0);
        assert!((d - 24.0).abs() < 1e-9, "{d}");
    }

    #[test]
    fn picks_within_limits() {
        let spots = [
            Spot { block: [0, 0, 0], target: 30.0, own: 20.0 },
            Spot { block: [1, 0, 0], target: 12.0, own: 2.0 },
            Spot { block: [2, 0, 0], target: 4.0, own: 0.0 },
        ];
        assert_eq!(best(&spots, 6.0, 8.0, true, 20.0).map(|s| s.block), Some([1, 0, 0]));
        assert_eq!(best(&spots, 6.0, 36.0, true, 20.0).map(|s| s.block), Some([1, 0, 0]), "anti suicide");
        assert_eq!(best(&spots, 6.0, 36.0, false, 20.0).map(|s| s.block), Some([0, 0, 0]));
    }
}
