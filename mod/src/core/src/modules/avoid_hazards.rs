//! Avoid Hazards: hazards collide like a full block, so you can't walk into them; pressure
//! plates and the cell over magma get a low cap you walk over. The avoid list: cacti, berry
//! bushes, fire, cobwebs, pressure plates, magma, lava, wither roses, powder snow.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "avoid_hazards";

pub const AVOID: &[&str] =
    &["Cacti", "Berry bushes", "Fire", "Cobwebs", "Pressure plates", "Magma", "Lava", "Wither roses", "Powder snow"];

pub fn info() -> Info {
    Info::new(ID, "Avoid Hazards", Category::Movement, "Keeps you from walking into cacti, fire, lava and the like.")
        .setting(Setting::multi(
            "avoid",
            "Avoid",
            AVOID,
            &["Cacti", "Berry bushes", "Fire", "Cobwebs", "Magma", "Lava", "Wither roses", "Powder snow"],
        ))
}

/// What Avoid Hazards gives block `name` (a full id) under the chosen hazards: `Some(true)` a
/// full block, `Some(false)` a low cap, None nothing.
pub fn shape(chosen: &[&str], name: &str) -> Option<bool> {
    let has = |h: &str| chosen.contains(&h);
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    if has("Cacti") && n == "cactus" {
        return Some(true);
    }
    if has("Berry bushes") && n == "sweet_berry_bush" {
        return Some(true);
    }
    if has("Fire") && (n == "fire" || n == "soul_fire") {
        return Some(true);
    }
    if has("Cobwebs") && n == "cobweb" {
        return Some(true);
    }
    if has("Pressure plates") && n.ends_with("pressure_plate") {
        return Some(false);
    }
    if has("Lava") && n == "lava" {
        return Some(true);
    }
    if has("Wither roses") && n == "wither_rose" {
        return Some(true);
    }
    if has("Powder snow") && n == "powder_snow" {
        return Some(true);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hazards_get_their_shapes() {
        let all = AVOID.to_vec();
        assert_eq!(shape(&all, "minecraft:cactus"), Some(true));
        assert_eq!(shape(&all, "minecraft:stone_pressure_plate"), Some(false));
        assert_eq!(shape(&all, "minecraft:stone"), None);
        assert_eq!(shape(&["Fire"], "minecraft:cactus"), None);
    }
}
