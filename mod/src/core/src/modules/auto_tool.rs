//! Auto Tool: while the player digs, the hotbar's fastest tool for the block is taken (the game's
//! own `Tool.getMiningSpeed`): prefer Fortune or Silk Touch, silk for ender chests, anti-break
//! with a percentage, switch back, require sneaking.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_tool";
pub const PREFER: &[&str] = &["fortune", "silk_touch", "none"];

pub fn info() -> Info {
    Info::new(ID, "Auto Tool", Category::World, "Takes the fastest tool in the hotbar for the block being dug.")
        .setting(
            Setting::choice("prefer", "Prefer", PREFER, "fortune")
                .help("Between tools as fast, the one with this enchantment."),
        )
        .setting(Setting::bool("silk_ender", "Silk for ender chests", true))
        .setting(Setting::bool("anti_break", "Anti break", false).help("Leaves tools nearly broken alone."))
        .setting(Setting::int("anti_break_pct", "Anti break at", 10, 1, 50).unit("%").shown_when("anti_break", &["on"]))
        .setting(
            Setting::bool("switch_back", "Switch back", false)
                .help("The slot held before comes back when digging stops."),
        )
        .setting(Setting::bool("sneak_only", "Only sneaking", false))
}

/// A hotbar item as the module weighs it for one block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tool {
    pub slot: usize,
    /// The game's mining speed of this item on the block (1 for a hand).
    pub speed: f32,
    pub silk: bool,
    pub fortune: u32,
    /// Durability left as a share (1 for one that does not wear).
    pub left: f32,
}

/// The options as `choose` takes them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub prefer: &'static str,
    pub silk_ender: bool,
    /// Durability share under which a tool is left alone (0 for none).
    pub anti_break: f32,
}

/// The slot to take for `block`, when another beats the held one.
pub fn choose(o: &Options, block: &str, held: usize, tools: &[Tool]) -> Option<usize> {
    let usable = |t: &&Tool| t.left > o.anti_break || t.left >= 1.0;
    let silk_wanted = o.silk_ender && block == "minecraft:ender_chest";
    let bonus = |t: &Tool| -> u32 {
        if silk_wanted {
            return u32::from(t.silk) * 10;
        }
        match o.prefer {
            "silk_touch" => u32::from(t.silk),
            "fortune" => t.fortune,
            _ => 0,
        }
    };
    let best = tools.iter().filter(usable).max_by(|a, b| {
        a.speed
            .total_cmp(&b.speed)
            .then(bonus(a).cmp(&bonus(b)))
            .then((b.slot == held).cmp(&(a.slot == held)).reverse())
    })?;
    let now = tools.iter().find(|t| t.slot == held);
    let better = match now {
        Some(h) => {
            best.speed > h.speed + 1e-3 || (best.speed >= h.speed - 1e-3 && bonus(best) > bonus(h)) || !usable(&h)
        }
        None => best.speed > 1.0,
    };
    (better && best.slot != held).then_some(best.slot)
}

/// What the module remembers: the slot held before it switched.
#[derive(Default)]
pub struct State {
    pub switched_from: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(slot: usize, speed: f32) -> Tool {
        Tool { slot, speed, silk: false, fortune: 0, left: 1.0 }
    }
    const O: Options = Options { prefer: "fortune", silk_ender: true, anti_break: 0.0 };

    #[test]
    fn the_fastest_then_the_preferred_enchantment() {
        let bar = [tool(0, 1.0), tool(1, 8.0), tool(2, 4.0)];
        assert_eq!(choose(&O, "minecraft:stone", 0, &bar), Some(1));
        assert_eq!(choose(&O, "minecraft:stone", 1, &bar), None, "held already");
        let fortune = Tool { fortune: 3, ..tool(3, 8.0) };
        assert_eq!(choose(&O, "minecraft:diamond_ore", 1, &[tool(1, 8.0), fortune]), Some(3));
        let silk = Tool { silk: true, ..tool(4, 8.0) };
        assert_eq!(choose(&O, "minecraft:ender_chest", 3, &[fortune, silk]), Some(4));
        assert_eq!(choose(&O, "minecraft:dirt", 0, &[tool(0, 1.0), tool(5, 1.0)]), None, "nothing faster");
    }

    #[test]
    fn anti_break_leaves_worn_tools() {
        let o = Options { anti_break: 0.1, ..O };
        let worn = Tool { left: 0.05, ..tool(1, 9.0) };
        assert_eq!(choose(&o, "minecraft:stone", 0, &[tool(0, 1.0), worn, tool(2, 4.0)]), Some(2));
    }
}
