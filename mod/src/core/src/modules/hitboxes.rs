//! Hitboxes: other entities' boxes are bigger for your crosshair, so clicks land from further
//! off (entities, expand, ignore friends, only on a weapon and its weapon kinds).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "hitboxes";

pub const WEAPONS: &[&str] = &["sword", "axe", "pickaxe", "shovel", "hoe", "mace", "trident", "spear"];

pub fn info() -> Info {
    Info::new(ID, "Hitboxes", Category::Combat, "Makes others' hitboxes bigger for your crosshair.")
        .setting(
            Setting::float("expand", "Expand", 0.5, 0.0, 2.0, 0.05).unit(" m").help("Added on every side of the box."),
        )
        .setting(Setting::bool("players", "Players", true).group("Targets"))
        .setting(Setting::bool("hostile", "Hostile", true).group("Targets"))
        .setting(Setting::bool("passive", "Passive", false).group("Targets"))
        .setting(Setting::bool("ignore_friends", "Ignore friends", true).group("Targets"))
        .setting(Setting::bool("weapon_only", "Only on weapon", false))
        .setting(Setting::multi("weapons", "Weapons", WEAPONS, WEAPONS).shown_when("weapon_only", &["on"]))
}

/// Which weapon kind an item id is (`minecraft:diamond_sword` → sword), if any.
pub fn weapon_kind(item: &str) -> Option<&'static str> {
    let name = item.strip_prefix("minecraft:").unwrap_or(item);
    if name == "mace" || name == "trident" {
        return WEAPONS.iter().copied().find(|w| *w == name);
    }
    // `_pickaxe` before `_axe`.
    ["pickaxe", "sword", "axe", "shovel", "hoe", "spear"].into_iter().find(|w| name.ends_with(&format!("_{w}")))
}

/// What the crosshair's pick needs, set by the game side each tick.
#[derive(Default)]
pub struct State {
    /// How far the boxes grow, while some are grown.
    pub expand: f64,
    /// The entity ids whose boxes grow, sorted.
    pub grown: Vec<u32>,
}

impl State {
    /// How much `id`'s box grows.
    pub fn grows(&self, id: u32) -> Option<f64> {
        (self.expand > 0.0 && self.grown.binary_search(&id).is_ok()).then_some(self.expand)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapons() {
        assert_eq!(weapon_kind("minecraft:diamond_pickaxe"), Some("pickaxe"));
        assert_eq!(weapon_kind("minecraft:netherite_axe"), Some("axe"));
        assert_eq!(weapon_kind("minecraft:mace"), Some("mace"));
        assert_eq!(weapon_kind("minecraft:stone_sword"), Some("sword"));
        assert_eq!(weapon_kind("minecraft:dirt"), None);
    }

    #[test]
    fn grows_listed_only() {
        let s = State { expand: 0.5, grown: vec![3, 9] };
        assert_eq!(s.grows(9), Some(0.5));
        assert_eq!(s.grows(4), None);
        assert_eq!(State { expand: 0.0, grown: vec![3] }.grows(3), None);
    }
}
