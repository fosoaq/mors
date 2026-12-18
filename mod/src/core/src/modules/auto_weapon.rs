//! Auto Weapon: the hotbar's best weapon whenever you hit something (sword or axe first, the most
//! damage, threshold, anti break).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_weapon";
pub const PREFER: &[&str] = &["damage", "sword", "axe"];

pub fn info() -> Info {
    Info::new(ID, "Auto Weapon", Category::Combat, "Takes your best weapon when you attack.")
        .setting(
            Setting::choice("prefer", "Prefer", PREFER, "sword")
                .help("Damage: the most damage. Sword or axe: that kind unless the other is far better."),
        )
        .setting(
            Setting::int("threshold", "Threshold", 4, 0, 10).help("How much more damage the other kind needs to win."),
        )
        .setting(Setting::bool("anti_break", "Anti break", false).help("Leaves weapons nearly broken alone."))
}

/// A hotbar item as a weapon.
#[derive(Clone, Debug, PartialEq)]
pub struct Weapon {
    pub slot: usize,
    pub item: String,
    pub sharpness: u32,
    /// Durability left as a share.
    pub left: f32,
}

/// The attack damage of an item (the game's `attack_damage` of each tier, rounded), sharpness added.
pub fn damage(w: &Weapon) -> f32 {
    let i = w.item.strip_prefix("minecraft:").unwrap_or(&w.item);
    let tier = |t: &str| -> Option<f32> {
        Some(match t {
            "wooden" | "golden" => 0.0,
            "stone" | "copper" => 1.0,
            "iron" => 2.0,
            "diamond" => 3.0,
            "netherite" => 4.0,
            _ => return None,
        })
    };
    let base = if let Some(t) = i.strip_suffix("_sword") {
        tier(t).map(|t| 4.0 + t)
    } else if let Some(t) = i.strip_suffix("_axe") {
        tier(t).map(|t| match t as u32 {
            0 => 7.0,
            1 | 2 => 9.0,
            _ => 9.0 + t - 2.0,
        })
    } else if i == "mace" {
        Some(6.0)
    } else if i == "trident" {
        Some(9.0)
    } else {
        None
    };
    base.map_or(0.0, |b| b + if w.sharpness > 0 { 0.5 * w.sharpness as f32 + 0.5 } else { 0.0 })
}

fn kind(item: &str) -> &'static str {
    if item.ends_with("_sword") {
        "sword"
    } else if item.ends_with("_axe") {
        "axe"
    } else {
        "other"
    }
}

/// The slot to switch to, if any better than the held one.
pub fn choose(weapons: &[Weapon], held: usize, prefer: &str, threshold: i64, anti_break: bool) -> Option<usize> {
    let usable: Vec<&Weapon> = weapons.iter().filter(|w| damage(w) > 0.0 && !(anti_break && w.left < 0.05)).collect();
    let best = |k: Option<&str>| {
        usable
            .iter()
            .filter(|w| k.is_none_or(|k| kind(&w.item) == k))
            .max_by(|a, b| damage(a).total_cmp(&damage(b)))
            .copied()
    };
    let pick = match prefer {
        "sword" | "axe" => {
            let other = if prefer == "sword" { "axe" } else { "sword" };
            match (best(Some(prefer)), best(Some(other))) {
                (Some(p), Some(o)) if damage(o) > damage(p) + threshold as f32 => Some(o),
                (Some(p), _) => Some(p),
                (None, o) => o.or_else(|| best(None)),
            }
        }
        _ => best(None),
    }?;
    let held_damage = weapons.iter().find(|w| w.slot == held).map_or(0.0, damage);
    (pick.slot != held && damage(pick) > held_damage).then_some(pick.slot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(slot: usize, item: &str) -> Weapon {
        Weapon { slot, item: format!("minecraft:{item}"), sharpness: 0, left: 1.0 }
    }

    #[test]
    fn picks() {
        let ws = [w(0, "stone_sword"), w(1, "diamond_axe"), w(2, "iron_sword"), w(3, "dirt")];
        assert_eq!(choose(&ws, 3, "sword", 4, false), Some(2));
        assert_eq!(choose(&ws, 3, "damage", 4, false), Some(1));
        assert_eq!(choose(&ws, 3, "sword", 1, false), Some(1), "the axe is 3 better, above a threshold of 1");
        assert_eq!(choose(&ws, 2, "sword", 4, false), None, "already holds it");
        assert_eq!(choose(&[w(0, "dirt")], 0, "sword", 4, false), None);
    }
}
