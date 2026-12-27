//! Infinity Miner: mines the blocks you name until you stop it, on its own, through the Baritone mod's
//! `/b mine`, which does the walking. When the tool is worn down it mines "repair blocks" instead
//! (coal, redstone...: the experience mends a Mending tool) until it is whole enough, and when the
//! inventory is full it stops, walks home or logs out.
//! Needs the Baritone mod (`/b`); without it the module turns itself off and says so.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "infinity_miner";

pub fn info() -> Info {
    Info::new(ID, "Infinity Miner", Category::World, "Mines the blocks you list on its own (needs the Baritone mod).")
        .setting(
            Setting::list("blocks", "Blocks", &["diamond_ore", "deepslate_diamond_ore"])
                .of(crate::setting::Ids::Blocks)
                .help("What to mine (block ids)."),
        )
        .setting(Setting::bool("by_seed", "Ores by seed", true).help(
            "Also goes to the ores the world seed predicts, even ones a server hides. Needs the seed (Seed Cracker).",
        ))
        .setting(Setting::bool("repair", "Repair the tool", true).help(
            "When the pickaxe is worn, mine the repair blocks for experience until it is mended (needs Mending).",
        ))
        .setting(
            Setting::list(
                "repair_blocks",
                "Repair blocks",
                &["coal_ore", "deepslate_coal_ore", "redstone_ore", "deepslate_redstone_ore", "nether_quartz_ore"],
            )
            .of(crate::setting::Ids::Blocks),
        )
        .setting(Setting::int("repair_below", "Repair below", 20, 1, 99).unit("%"))
        .setting(Setting::int("mine_above", "Mine again above", 70, 1, 99).unit("%"))
        .setting(Setting::choice("when_full", "When the inventory is full", &["Stop", "Walk home", "Log out"], "Stop"))
}

/// What it is mining now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Target,
    Repair,
}

#[derive(Debug, Default)]
pub struct State {
    /// Where it started, for "Walk home".
    pub home: Option<[i32; 3]>,
    /// The mode `/b mine` was last sent for (none: nothing sent, or stopped).
    pub mode: Option<Mode>,
    /// Ticks since it last looked.
    pub ticks: u32,
    /// The inventory was found full and the plan for it was carried out.
    pub finished: bool,
    /// The places of the seed last sent to Baritone, sorted.
    pub hinted: Vec<[i32; 3]>,
    /// Ticks spent waiting for the seed's ores around the player before setting off.
    pub waited: u32,
}

/// The mode after a look at the tool: from Target to Repair when the tool is at or under `below` per cent, back when it
/// is at or over `above`; no tool to read (`None`) or repairing off keeps Target.
pub fn next_mode(current: Mode, tool_percent: Option<f64>, repair: bool, below: f64, above: f64) -> Mode {
    let Some(p) = tool_percent.filter(|_| repair) else { return Mode::Target };
    match current {
        Mode::Target if p <= below => Mode::Repair,
        Mode::Repair if p >= above => Mode::Target,
        m => m,
    }
}

/// The Baritone command line for a mode, without the slash: `b mine diamond_ore deepslate_diamond_ore`.
/// Names are ids without the namespace, at most 20 words, only letters, digits and `_`.
pub fn command(blocks: &[String]) -> Option<String> {
    let words: Vec<String> = blocks
        .iter()
        .map(|b| b.trim().trim_start_matches("minecraft:").to_lowercase())
        .filter(|b| !b.is_empty() && b.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
        .take(20)
        .collect();
    (!words.is_empty()).then(|| format!("b mine {}", words.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_repairs_when_worn_and_mines_again_when_mended() {
        assert_eq!(next_mode(Mode::Target, Some(50.0), true, 20.0, 70.0), Mode::Target);
        assert_eq!(next_mode(Mode::Target, Some(20.0), true, 20.0, 70.0), Mode::Repair);
        assert_eq!(next_mode(Mode::Repair, Some(50.0), true, 20.0, 70.0), Mode::Repair);
        assert_eq!(next_mode(Mode::Repair, Some(70.0), true, 20.0, 70.0), Mode::Target);
        assert_eq!(next_mode(Mode::Target, Some(5.0), false, 20.0, 70.0), Mode::Target);
        assert_eq!(next_mode(Mode::Repair, None, true, 20.0, 70.0), Mode::Target);
    }

    #[test]
    fn the_command_takes_clean_block_ids_only() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            command(&l(&["minecraft:Diamond_Ore", "deepslate_diamond_ore"])).as_deref(),
            Some("b mine diamond_ore deepslate_diamond_ore")
        );
        assert_eq!(command(&l(&["iron_ore; stop", "gold ore", ""])), None);
        assert_eq!(command(&[]), None);
    }
}
