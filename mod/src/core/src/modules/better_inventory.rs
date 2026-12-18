//! Better Inventory: an item cooling down shows how much is left as text over its icon, wherever
//! items are drawn (percentage, ticks or seconds, scale, colour). The container view is Better
//! Tooltips' and the game's own bundle/shulker tooltip.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "better_inventory";

pub fn info() -> Info {
    Info::new(ID, "Better Inventory", Category::Render, "Shows the time left on items cooling down.")
        .setting(Setting::choice("mode", "Cooldown text", &["percentage", "ticks", "seconds"], "seconds"))
        .setting(Setting::float("scale", "Scale", 1.0, 0.25, 2.0, 0.05))
        .setting(Setting::color("color", "Color", 0xFFFF_FFFF))
}

/// The text for a cooldown `left` ticks from its end, `percent` (0..1) of it left.
pub fn text(mode: &str, left: i32, percent: f32) -> String {
    match mode {
        "percentage" => format!("{}%", (percent * 100.0) as i32),
        "ticks" => left.to_string(),
        _ => {
            let s = left as f32 * 0.05;
            if s > 1.0 { format!("{}s", s as i32) } else { format!("{s:.1}s") }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn texts() {
        assert_eq!(super::text("percentage", 10, 0.456), "45%");
        assert_eq!(super::text("ticks", 37, 0.5), "37");
        assert_eq!(super::text("seconds", 37, 0.5), "1s");
        assert_eq!(super::text("seconds", 9, 0.1), "0.5s");
    }
}
