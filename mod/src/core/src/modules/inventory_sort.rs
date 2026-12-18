//! Inventory Sort: sorts player inventory and chest-like storage containers cleanly using
//! ordinary slot clicks (`Pickup` merges + cycle swaps) and overrides the game's basic sort UI
//! with configurable ordering, buttons, and hotkey support.

use crate::module::{Category, Info};
use crate::setting::Setting;

pub const ID: &str = "inventory_sort";
pub const ORDERS: &[&str] = &["category", "name", "count", "id"];

pub fn info() -> Info {
    Info::new(
        ID,
        "Inventory Sort",
        Category::Player,
        "Sorts chests and player inventories with category/name/count/ID ordering and merges partial stacks.",
    )
    .alias("sort")
    .alias("inv_sort")
    .safe()
    .setting(Setting::choice("order", "Order", ORDERS, "category"))
    .setting(Setting::bool("buttons", "Show buttons", true).help("Draw sort buttons on inventory and storage screens."))
    .setting(
        Setting::bool("merge_stacks", "Merge stacks", true)
            .help("Combine partial stacks of identical items before ordering."),
    )
    .setting(
        Setting::bool("include_hotbar", "Include hotbar", false)
            .help("Include hotbar slots when sorting your inventory."),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotItem {
    pub class: u64,
    pub category: u8,
    pub name: String,
    pub id: String,
    pub count: u32,
    pub max_stack: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    Category,
    Name,
    Count,
    Id,
}

impl Order {
    pub fn from_choice(c: &str) -> Self {
        match c {
            "name" => Self::Name,
            "count" => Self::Count,
            "id" => Self::Id,
            _ => Self::Category,
        }
    }
}

pub fn item_category(id: &str) -> u8 {
    let s = id.strip_prefix("minecraft:").unwrap_or(id);
    if s.ends_with("_sword") || s == "bow" || s == "crossbow" || s == "trident" || s == "mace" {
        0
    } else if s.ends_with("_pickaxe")
        || s.ends_with("_axe")
        || s.ends_with("_shovel")
        || s.ends_with("_hoe")
        || s == "shears"
    {
        1
    } else if s.ends_with("_helmet")
        || s.ends_with("_chestplate")
        || s.ends_with("_leggings")
        || s.ends_with("_boots")
        || s == "shield"
        || s == "totem_of_undying"
        || s == "elytra"
    {
        2
    } else if matches!(
        s,
        "golden_apple" | "enchanted_golden_apple" | "cooked_beef" | "cooked_porkchop" | "bread" | "golden_carrot"
    ) || s.ends_with("potion")
    {
        3
    } else if s.ends_with("_ore")
        || s.ends_with("_ingot")
        || matches!(s, "diamond" | "emerald" | "netherite_scrap" | "coal" | "lapis_lazuli" | "redstone")
    {
        4
    } else {
        5
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SimStack {
    class: u64,
    count: u32,
    max: u32,
}

struct Sim {
    slots: Vec<Option<SimStack>>,
    hand: Option<SimStack>,
    ops: Vec<usize>,
}

impl Sim {
    fn full(s: SimStack) -> bool {
        s.count >= s.max
    }

    fn click(&mut self, slot: usize) {
        self.ops.push(slot);
        match (self.hand, self.slots[slot]) {
            (None, None) => {}
            (None, Some(s)) => {
                self.hand = Some(s);
                self.slots[slot] = None;
            }
            (Some(h), None) => {
                self.slots[slot] = Some(h);
                self.hand = None;
            }
            (Some(h), Some(s)) if h.class == s.class => {
                let take = (s.max.saturating_sub(s.count)).min(h.count);
                if take == 0 {
                    // Identical full stack or hand smaller: swap only if different counts
                    if h.count != s.count {
                        self.slots[slot] = Some(h);
                        self.hand = Some(s);
                    }
                } else {
                    self.slots[slot] = Some(SimStack { count: s.count + take, ..s });
                    let left = h.count - take;
                    self.hand = (left > 0).then_some(SimStack { count: left, ..h });
                }
            }
            (Some(h), Some(s)) => {
                self.slots[slot] = Some(h);
                self.hand = Some(s);
            }
        }
    }
}

/// Plans left-click slot indices (within `0..slots.len()`) to merge partial stacks and sort into order.
pub fn plan_sort(slots: &[Option<SlotItem>], order: Order, merge_stacks: bool) -> Vec<usize> {
    let mut sim = Sim {
        slots: slots
            .iter()
            .map(|o| o.as_ref().map(|s| SimStack { class: s.class, count: s.count, max: s.max_stack.max(1) }))
            .collect(),
        hand: None,
        ops: Vec::new(),
    };

    if merge_stacks {
        loop {
            let mut merged = false;
            let mut classes: Vec<u64> =
                sim.slots.iter().filter_map(|o| o.filter(|s| !Sim::full(*s)).map(|s| s.class)).collect();
            classes.sort_unstable();
            classes.dedup();
            for class in classes {
                let partials: Vec<usize> = (0..sim.slots.len())
                    .filter(|&i| sim.slots[i].is_some_and(|s| s.class == class && !Sim::full(s)))
                    .collect();
                let [first @ .., last] = partials.as_slice() else {
                    continue;
                };
                if first.is_empty() {
                    continue;
                }
                sim.click(*last);
                for &i in first {
                    if sim.hand.is_none() {
                        break;
                    }
                    sim.click(i);
                }
                if sim.hand.is_some() {
                    sim.click(*last);
                }
                merged = true;
            }
            if !merged {
                break;
            }
        }
    }

    // Build sorted target from post-merge simulation state using original SlotItem metadata by class.
    let meta = |class: u64| -> Option<&SlotItem> { slots.iter().flatten().find(|s| s.class == class) };
    let mut indexed: Vec<SimStack> = sim.slots.iter().flatten().copied().collect();
    indexed.sort_by(|a, b| {
        let ma = meta(a.class);
        let mb = meta(b.class);
        match order {
            Order::Category => ma
                .map(|m| m.category)
                .cmp(&mb.map(|m| m.category))
                .then_with(|| ma.map(|m| m.name.as_str()).cmp(&mb.map(|m| m.name.as_str())))
                .then_with(|| b.count.cmp(&a.count)),
            Order::Name => {
                ma.map(|m| m.name.as_str()).cmp(&mb.map(|m| m.name.as_str())).then_with(|| b.count.cmp(&a.count))
            }
            Order::Count => {
                b.count.cmp(&a.count).then_with(|| ma.map(|m| m.name.as_str()).cmp(&mb.map(|m| m.name.as_str())))
            }
            Order::Id => ma.map(|m| m.id.as_str()).cmp(&mb.map(|m| m.id.as_str())).then_with(|| b.count.cmp(&a.count)),
        }
    });

    let mut target: Vec<Option<SimStack>> = vec![None; sim.slots.len()];
    for (idx, s) in indexed.into_iter().enumerate() {
        target[idx] = Some(s);
    }

    let n = sim.slots.len();
    for i in 0..n {
        if sim.slots[i] == target[i] {
            continue;
        }
        let Some(goal) = target[i] else {
            // Put item currently at `i` into an empty target slot further ahead.
            let Some(empty) = (i + 1..n).find(|&j| sim.slots[j].is_none() && target[j].is_none()) else {
                continue;
            };
            sim.click(i);
            sim.click(empty);
            continue;
        };
        let Some(j) = (i + 1..n).find(|&j| sim.slots[j] == Some(goal)) else {
            continue;
        };
        sim.click(j);
        sim.click(i);
        if sim.hand.is_some() {
            sim.click(j);
        }
    }
    sim.ops
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, count: u32) -> SlotItem {
        let name = id.strip_prefix("minecraft:").unwrap_or(id).to_owned();
        let class = id.bytes().fold(0u64, |acc, b| acc.wrapping_mul(131).wrapping_add(u64::from(b)));
        SlotItem { class, category: item_category(id), name, id: id.into(), count, max_stack: 64 }
    }

    #[test]
    fn merges_partial_stacks_and_sorts_by_category() {
        let slots = vec![
            None,
            Some(item("minecraft:stone", 20)),
            Some(item("minecraft:diamond_sword", 1)),
            Some(item("minecraft:stone", 30)),
        ];
        let ops = plan_sort(&slots, Order::Category, true);
        assert!(!ops.is_empty());
        // Replay ops on Sim to verify sword ends in slot 0 and 50 stones end in slot 1.
        let mut s = Sim {
            slots: slots
                .iter()
                .map(|o| o.as_ref().map(|x| SimStack { class: x.class, count: x.count, max: x.max_stack }))
                .collect(),
            hand: None,
            ops: Vec::new(),
        };
        for op in ops {
            s.click(op);
        }
        assert!(s.hand.is_none());
        assert_eq!(s.slots[0].unwrap().count, 1);
        assert_eq!(s.slots[1].unwrap().count, 50);
    }
}
