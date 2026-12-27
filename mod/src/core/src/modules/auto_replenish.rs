//! Auto Replenish: refills hotbar stacks from the inventory (minimum count, delay, off hand,
//! unstackables, excluded items).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_replenish";

pub fn info() -> Info {
    Info::new(ID, "Auto Replenish", Category::Player, "Refills your hotbar from the inventory as stacks run low.")
        .setting(Setting::int("min", "Refill below", 8, 1, 63).help("A stack with fewer items is topped up."))
        .setting(Setting::int("delay", "Delay", 1, 0, 20).unit("ticks"))
        .setting(Setting::bool("offhand", "Off hand", true))
        .setting(
            Setting::bool("unstackable", "Unstackables", true)
                .help("A used-up tool or potion is replaced by the same kind."),
        )
        .setting(
            Setting::list("skip", "Leave items", &[]).of(crate::setting::Ids::Items).help("Item ids never refilled."),
        )
}

/// A hotbar slot as Auto Replenish sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slot {
    pub item: Option<String>,
    pub count: u32,
    pub max: u32,
}

/// Whether a hotbar slot needs refilling: the item it held (`was` when now empty) runs low.
pub fn wants(now: &Slot, was: Option<&str>, min: i64) -> Option<String> {
    match &now.item {
        Some(item) if now.max > 1 && i64::from(now.count) < min && now.count < now.max => Some(item.clone()),
        Some(_) => None,
        None => was.map(str::to_owned),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_or_gone() {
        let s = |item: Option<&str>, count, max| Slot { item: item.map(str::to_owned), count, max };
        assert_eq!(wants(&s(Some("minecraft:stone"), 3, 64), None, 8).as_deref(), Some("minecraft:stone"));
        assert_eq!(wants(&s(Some("minecraft:stone"), 30, 64), None, 8), None);
        assert_eq!(wants(&s(Some("minecraft:diamond_sword"), 1, 1), None, 8), None);
        assert_eq!(wants(&s(None, 0, 0), Some("minecraft:stone"), 8).as_deref(), Some("minecraft:stone"));
        assert_eq!(wants(&s(None, 0, 0), None, 8), None);
    }
}
