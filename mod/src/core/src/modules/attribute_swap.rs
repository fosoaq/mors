//! Attribute Swap: the hit is dealt with another hotbar item, swapped in for the blow and back
//! after, so its enchantments and attributes count (simple target slot, smart mode with shield
//! breaker, mace on a fall, swap back delay).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "attribute_swap";

pub fn info() -> Info {
    Info::new(ID, "Attribute Swap", Category::Combat, "Hits with another hotbar item, swapped in for the blow.")
        .setting(
            Setting::choice("mode", "Mode", &["slot", "smart"], "smart")
                .help("A fixed slot, or the item that suits the hit."),
        )
        .setting(Setting::int("slot", "Target slot", 1, 1, 9).shown_when("mode", &["slot"]))
        .setting(
            Setting::bool("shield", "Shield breaker", true)
                .group("Smart")
                .help("An axe against a raised shield.")
                .shown_when("mode", &["smart"]),
        )
        .setting(
            Setting::bool("mace", "Mace on a fall", true)
                .group("Smart")
                .help("A mace when falling 1.5 blocks or more.")
                .shown_when("mode", &["smart"]),
        )
        .setting(
            Setting::bool("fire", "Fire aspect", true)
                .group("Smart")
                .help("A fire aspect item against a mob not burning.")
                .shown_when("mode", &["smart"]),
        )
        .setting(Setting::int("back", "Swap back delay", 1, 0, 10).unit(" ticks"))
}

/// What the smart mode knows of a hotbar item.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub slot: usize,
    pub id: String,
    pub fire_aspect: u32,
}

/// What the smart mode knows of the blow.
#[derive(Clone, Copy, Debug, Default)]
pub struct Blow {
    pub target_blocking: bool,
    pub target_burning: bool,
    pub falling: f64,
}

/// The hotbar slot the smart mode swaps to, if any; `held` is the slot in hand.
pub fn smart(items: &[Item], blow: Blow, held: usize, shield: bool, mace: bool, fire: bool) -> Option<usize> {
    let find = |f: &dyn Fn(&Item) -> bool| items.iter().find(|i| f(i)).map(|i| i.slot);
    let pick = if shield && blow.target_blocking {
        find(&|i| i.id.ends_with("_axe"))
    } else if mace && blow.falling >= 1.5 {
        find(&|i| i.id == "minecraft:mace")
    } else if fire && !blow.target_burning {
        find(&|i| i.fire_aspect > 0)
    } else {
        None
    };
    pick.filter(|&s| s != held)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks() {
        let items = vec![
            Item { slot: 0, id: "minecraft:diamond_sword".into(), fire_aspect: 0 },
            Item { slot: 2, id: "minecraft:iron_axe".into(), fire_aspect: 0 },
            Item { slot: 3, id: "minecraft:mace".into(), fire_aspect: 0 },
            Item { slot: 4, id: "minecraft:golden_sword".into(), fire_aspect: 2 },
        ];
        let b = Blow { target_blocking: true, ..Blow::default() };
        assert_eq!(smart(&items, b, 0, true, true, true), Some(2));
        let b = Blow { falling: 3.0, target_burning: true, ..Blow::default() };
        assert_eq!(smart(&items, b, 0, true, true, true), Some(3));
        let b = Blow::default();
        assert_eq!(smart(&items, b, 0, true, true, true), Some(4));
        assert_eq!(smart(&items, b, 4, true, true, true), None, "already held");
    }
}
