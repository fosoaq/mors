//! Auto Smelter: an open furnace, smoker or blast furnace is fed from your inventory and emptied
//! into it (fuel items, smeltable items, off when out of items, auto close).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_smelter";

pub fn info() -> Info {
    Info::new(ID, "Auto Smelter", Category::World, "Feeds and empties the furnace you open.")
        .setting(Setting::list("fuel", "Fuel", &["coal", "charcoal", "coal_block"]).of(crate::setting::Ids::Items))
        .setting(
            Setting::list(
                "smelt",
                "Smelt",
                &[
                    "raw_iron",
                    "raw_gold",
                    "raw_copper",
                    "iron_ore",
                    "gold_ore",
                    "copper_ore",
                    "deepslate_iron_ore",
                    "deepslate_gold_ore",
                    "deepslate_copper_ore",
                    "ancient_debris",
                ],
            )
            .of(crate::setting::Ids::Items),
        )
        .setting(Setting::bool("off", "Off when out of items", false))
        .setting(Setting::bool("close", "Close when done", false))
}

/// Furnace-like menus.
pub fn furnace(menu: &str) -> bool {
    matches!(menu.strip_prefix("minecraft:").unwrap_or(menu), "furnace" | "smoker" | "blast_furnace")
}

/// What to do next with the furnace's three slots (input, fuel, output) and the inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// The output shift-clicked out.
    TakeOutput,
    /// This inventory slot shift-clicked in (the furnace puts fuel and smeltables in place).
    Put(usize),
    Done,
}

pub fn next(
    input_empty: bool,
    fuel_empty: bool,
    output_full: bool,
    fuel_slot: Option<usize>,
    smelt_slot: Option<usize>,
) -> Move {
    if output_full {
        return Move::TakeOutput;
    }
    if fuel_empty && let Some(s) = fuel_slot {
        return Move::Put(s);
    }
    if input_empty && let Some(s) = smelt_slot {
        return Move::Put(s);
    }
    Move::Done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order() {
        assert_eq!(next(true, true, true, Some(3), Some(4)), Move::TakeOutput);
        assert_eq!(next(true, true, false, Some(3), Some(4)), Move::Put(3));
        assert_eq!(next(true, false, false, Some(3), Some(4)), Move::Put(4));
        assert_eq!(next(false, false, false, Some(3), Some(4)), Move::Done);
        assert!(furnace("minecraft:blast_furnace"));
    }
}
