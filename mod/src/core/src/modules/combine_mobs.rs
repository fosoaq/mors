//! Combine Mobs: mobs of one kind standing in the same block are drawn as one, with their count
//! over it (a mob farm's pile becomes a single cow "×37"): same kind and age, same block; armor
//! stands and carts optional.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::{BTreeSet, HashMap};

pub const ID: &str = "combine_mobs";

pub fn info() -> Info {
    Info::new(
        ID,
        "Combine Mobs",
        Category::Render,
        "Mobs of one kind in the same block are drawn as one, with their count.",
    )
    .setting(Setting::bool("count", "Show the count", true))
    .setting(Setting::bool("stands", "Armor stands too", false))
}

/// One mob this frame: its id, kind, whether a baby, its block.
#[derive(Clone, Debug, PartialEq)]
pub struct Mob<'a> {
    pub id: u32,
    pub kind: &'a str,
    pub baby: bool,
    pub block: [i32; 3],
}

/// Which mobs are drawn for the others: each group's first, with how many it stands for (more
/// than one), and the ids hidden behind them.
pub fn group(mobs: &[Mob<'_>], stands: bool) -> (Vec<(u32, usize)>, BTreeSet<u32>) {
    let mut groups: HashMap<(&str, bool, [i32; 3]), (u32, usize)> = HashMap::new();
    let mut hidden = BTreeSet::new();
    for m in mobs {
        if m.kind == "minecraft:player" || (m.kind == "minecraft:armor_stand" && !stands) {
            continue;
        }
        let g = groups.entry((m.kind, m.baby, m.block)).or_insert((m.id, 0));
        g.1 += 1;
        if g.0 != m.id {
            hidden.insert(m.id);
        }
    }
    let mut shown: Vec<(u32, usize)> = groups.into_values().filter(|g| g.1 > 1).collect();
    shown.sort_unstable();
    (shown, hidden)
}

/// The ids Mors hid, so they can be given back.
#[derive(Default)]
pub struct State {
    pub hidden: BTreeSet<u32>,
    /// The groups' first mobs and their counts, for the labels.
    pub shown: Vec<(u32, usize)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mob(id: u32, kind: &'static str, baby: bool, block: [i32; 3]) -> Mob<'static> {
        Mob { id, kind, baby, block }
    }

    #[test]
    fn a_pile_is_one() {
        let mobs = [
            mob(1, "minecraft:cow", false, [0, 64, 0]),
            mob(2, "minecraft:cow", false, [0, 64, 0]),
            mob(3, "minecraft:cow", false, [0, 64, 0]),
            mob(4, "minecraft:cow", true, [0, 64, 0]),
            mob(5, "minecraft:pig", false, [0, 64, 0]),
            mob(6, "minecraft:cow", false, [1, 64, 0]),
            mob(7, "minecraft:player", false, [0, 64, 0]),
            mob(8, "minecraft:player", false, [0, 64, 0]),
            mob(9, "minecraft:armor_stand", false, [0, 64, 0]),
            mob(10, "minecraft:armor_stand", false, [0, 64, 0]),
        ];
        let (shown, hidden) = group(&mobs, false);
        assert_eq!(shown, vec![(1, 3)]);
        assert_eq!(hidden.into_iter().collect::<Vec<_>>(), vec![2, 3]);
        let (shown, _) = group(&mobs, true);
        assert_eq!(shown, vec![(1, 3), (9, 2)]);
    }
}
