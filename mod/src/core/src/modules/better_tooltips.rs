//! Better Tooltips: more on an item's tooltip — durability as numbers, the stack's count and its
//! item id.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "better_tooltips";

pub fn info() -> Info {
    Info::new(ID, "Better Tooltips", Category::Render, "Shows durability, counts and ids on item tooltips.")
        .safe()
        .setting(Setting::bool("durability", "Durability", true))
        .setting(Setting::bool("count", "Stack count", false))
        .setting(Setting::bool("id", "Item id", false).help("Shown by the game itself with advanced tooltips (F3+H)."))
}

/// The durability line and its colour (ARGB): green, yellow, red as it wears.
pub fn durability(damage: u32, max: u32) -> (String, u32) {
    let left = max.saturating_sub(damage);
    let share = if max == 0 { 0.0 } else { left as f32 / max as f32 };
    let color = if share > 0.5 {
        0xFF55FF55
    } else if share > 0.2 {
        0xFFFFFF55
    } else {
        0xFFFF5555
    };
    (format!("Durability: {left} / {max}"), color)
}

#[cfg(test)]
mod tests {
    #[test]
    fn durability_counts_what_is_left() {
        assert_eq!(super::durability(200, 1561), ("Durability: 1361 / 1561".into(), 0xFF55FF55));
        assert_eq!(super::durability(1500, 1561).1, 0xFFFF5555);
    }
}
