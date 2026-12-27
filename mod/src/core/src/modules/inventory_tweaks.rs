//! Inventory Tweaks: sorting (a middle click in the inventory), dropping junk on its own, and
//! XCarry (the crafting grid kept as four more slots): sort key, sorting delay, disable in
//! creative, auto drop items with exclude hotbar / only full stacks, xcarry.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "inventory_tweaks";
pub const SORT_BY: &[&str] = &["name", "count"];

pub fn info() -> Info {
    Info::new(
        ID,
        "Inventory Tweaks",
        Category::Player,
        "Sorts the inventory, drops junk and keeps the crafting grid as storage.",
    )
    .setting(Setting::bool("sort", "Sorting", true).help("A middle click in the inventory sorts it.").group("Sorting"))
    .setting(Setting::choice("sort_by", "Sort by", SORT_BY, "name").group("Sorting"))
    .setting(Setting::bool("sort_hotbar", "Sort the hotbar", false).group("Sorting"))
    .setting(Setting::int("sort_delay", "Sort delay", 1, 0, 10).unit("ticks").group("Sorting"))
    .setting(Setting::bool("no_creative", "Not in creative", true).group("Sorting"))
    .setting(
        Setting::list("drop", "Auto drop items", &[])
            .of(crate::setting::Ids::Items)
            .help("Item ids thrown out as soon as they are picked up.")
            .group("Auto drop"),
    )
    .setting(Setting::bool("drop_hotbar", "Drop from the hotbar", false).group("Auto drop"))
    .setting(Setting::bool("drop_full", "Only full stacks", false).group("Auto drop"))
    .setting(
        Setting::bool("xcarry", "XCarry", false)
            .help("The server is never told the inventory closed: what is in the crafting grid stays there."),
    )
}

/// A slot as sorting sees it: the item and the count, or empty.
pub type Slot = Option<(String, u32)>;

/// The order `sort` wants.
fn target(slots: &[Slot], by: &str) -> Vec<Slot> {
    let mut t: Vec<Slot> = slots.to_vec();
    t.sort_by(|a, b| match (a, b) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, _) => std::cmp::Ordering::Greater,
        (_, None) => std::cmp::Ordering::Less,
        (Some(x), Some(y)) => {
            if by == "count" {
                y.1.cmp(&x.1).then(x.0.cmp(&y.0))
            } else {
                x.0.cmp(&y.0).then(y.1.cmp(&x.1))
            }
        }
    });
    t
}

/// The next move of a sort: the stack at index `from` goes to index `to` (and what was there
/// goes back to `from`), or `None` when sorted.
pub fn next_swap(slots: &[Slot], by: &str) -> Option<(usize, usize)> {
    let t = target(slots, by);
    let i = (0..slots.len()).find(|&i| slots[i] != t[i])?;
    let j = (i + 1..slots.len())
        .find(|&j| slots[j] == t[i] && slots[j] != t[j])
        .or_else(|| (i + 1..slots.len()).find(|&j| slots[j] == t[i]))?;
    Some((j, i))
}

/// What Inventory Tweaks remembers: a sort under way (moves left before it gives up).
#[derive(Default)]
pub struct State {
    pub sorting: u32,
    pub wait: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: &str, c: u32) -> Slot {
        Some((n.to_string(), c))
    }

    #[test]
    fn sorts() {
        let mut slots = vec![None, s("b", 1), s("a", 5), None, s("a", 64)];
        let mut moves = 0;
        while let Some((from, to)) = next_swap(&slots, "name") {
            slots.swap(from, to);
            moves += 1;
            assert!(moves < 10);
        }
        assert_eq!(slots, vec![s("a", 64), s("a", 5), s("b", 1), None, None]);
        assert_eq!(next_swap(&slots, "name"), None);
    }
}
