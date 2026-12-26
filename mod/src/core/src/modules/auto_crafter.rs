//! Auto Crafter: with a crafting table open, the items you list are crafted over and over from
//! your inventory through the recipe book (as a click on a recipe does), each result taken out
//! (the items, all at once, the delay).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_crafter";

pub fn info() -> Info {
    Info::new(ID, "Auto Crafter", Category::Player, "Crafts the items you list in the crafting table you open.")
        .setting(Setting::list("items", "Items", &["stick", "crafting_table", "torch"]).of(crate::setting::Ids::Items))
        .setting(Setting::bool("max", "As many as it can", true).help("Fills the grid for a full stack at a time."))
        .setting(Setting::int("delay", "Delay", 2, 0, 20).unit(" ticks"))
}

/// The recipes the server's recipe book holds (id, result item), and where crafting is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub recipes: Vec<(i32, String)>,
    pub next: usize,
    pub wait: u32,
    /// Recipes placed in a row that gave nothing (all of them: nothing more to craft).
    pub misses: usize,
    /// The crafting window this was for.
    pub window: Option<i32>,
}

impl State {
    pub fn add(&mut self, replace: bool, entries: impl IntoIterator<Item = (i32, String)>) {
        if replace {
            self.recipes.clear();
        }
        for (id, item) in entries {
            if !self.recipes.iter().any(|r| r.0 == id) && self.recipes.len() < 4096 {
                self.recipes.push((id, item));
            }
        }
    }

    pub fn remove(&mut self, ids: &[i32]) {
        self.recipes.retain(|r| !ids.contains(&r.0));
    }

    /// The recipes for the listed items, in the list's order.
    pub fn wanted(&self, list: &[String]) -> Vec<(i32, String)> {
        let short = |s: &str| s.trim().trim_start_matches("minecraft:").to_string();
        list.iter()
            .flat_map(|l| {
                let l = short(l);
                self.recipes.iter().filter(move |r| short(&r.1) == l).cloned().collect::<Vec<_>>()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn wanted_in_list_order() {
        let mut s = super::State::default();
        s.add(
            false,
            [
                (1, "minecraft:torch".to_string()),
                (2, "minecraft:stick".to_string()),
                (3, "minecraft:stone".to_string()),
            ],
        );
        let w = s.wanted(&["stick".into(), "torch".into()]);
        assert_eq!(w.iter().map(|r| r.0).collect::<Vec<_>>(), [2, 1]);
        s.remove(&[2]);
        assert_eq!(s.wanted(&["stick".into()]).len(), 0);
    }
}
