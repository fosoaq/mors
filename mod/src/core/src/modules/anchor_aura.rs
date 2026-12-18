//! Anchor Aura: outside the Nether, a respawn anchor placed by the nearest enemy, charged with
//! glowstone and set off (place range, target range, min damage, max self damage, anti suicide,
//! delays).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anchor_aura";

pub fn info() -> Info {
    Info::new(ID, "Anchor Aura", Category::Combat, "Blows up respawn anchors at your enemies.")
        .setting(Setting::float("target_range", "Target range", 8.0, 3.0, 16.0, 0.5).unit(" m"))
        .setting(Setting::float("place_range", "Place range", 4.5, 1.0, 6.0, 0.1).unit(" m"))
        .setting(Setting::float("min_damage", "Minimum damage", 6.0, 0.0, 36.0, 0.5))
        .setting(Setting::float("max_self", "Maximum self damage", 8.0, 0.0, 36.0, 0.5))
        .setting(Setting::bool("anti_suicide", "Anti suicide", true))
        .setting(
            Setting::int("delay", "Delay", 2, 0, 20).unit(" ticks").help("Between each step: place, charge, blow."),
        )
        .setting(Setting::bool("players", "Players", true).group("Targets"))
        .setting(Setting::bool("mobs", "Hostile mobs", false).group("Targets"))
}

/// A respawn anchor's explosion power.
pub const POWER: f64 = 5.0;

/// `ServerExplosion`'s damage at `distance` with `exposure`, for an anchor (power 5).
pub fn raw_damage(distance: f64, exposure: f64) -> f64 {
    let reach = POWER * 2.0;
    if distance > reach {
        return 0.0;
    }
    let d = (1.0 - distance / reach) * exposure;
    ((d * d + d) / 2.0 * 7.0 * reach + 1.0).floor()
}

/// Where Anchor Aura is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    /// Placed at the block; ticks to wait.
    Placed([i32; 3], u32),
    /// Charged; ticks to wait before blowing it.
    Charged([i32; 3], u32),
    /// Done; ticks before the next.
    Cooling(u32),
}

#[cfg(test)]
mod tests {
    #[test]
    fn damage() {
        assert_eq!(super::raw_damage(0.0, 1.0), 71.0);
        assert_eq!(super::raw_damage(11.0, 1.0), 0.0);
    }
}
