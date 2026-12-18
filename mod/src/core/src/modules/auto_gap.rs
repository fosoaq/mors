//! Auto Gap: eats a golden apple when you need one (enchanted apples allowed, below a health, on
//! fire without Fire Resistance, absorption gone, always) through Auto Eat's eating (slot, bite
//! held, slot back).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_gap";

pub fn info() -> Info {
    Info::new(ID, "Auto Gap", Category::Player, "Eats a golden apple when your health is low.")
        .setting(Setting::int("health", "Below health", 12, 1, 20).help("Health in half hearts (with absorption)."))
        .setting(Setting::bool("egap", "Enchanted apples", true))
        .setting(Setting::bool("prefer_egap", "Enchanted first", false))
        .setting(Setting::bool("fire", "On fire", true).help("Also when burning without Fire Resistance."))
        .setting(
            Setting::bool("absorption", "Keep absorption", false).help("Also whenever the absorption hearts are gone."),
        )
}

/// What Auto Gap reads of the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Need {
    pub health: f32,
    pub absorption: f32,
    pub burning: bool,
    pub fire_resistant: bool,
}

/// Whether an apple is wanted now.
pub fn wanted(n: Need, below: i64, fire: bool, absorption: bool) -> bool {
    n.health + n.absorption < below as f32
        || (fire && n.burning && !n.fire_resistant)
        || (absorption && n.absorption <= 0.0)
}

/// Which apple: the slots of golden and enchanted golden apples (`(slot, enchanted)`).
pub fn pick(apples: &[(usize, bool)], egap: bool, prefer_egap: bool) -> Option<usize> {
    let plain = apples.iter().find(|(_, e)| !e).map(|(s, _)| *s);
    let enchanted = apples.iter().find(|(_, e)| *e && egap).map(|(s, _)| *s);
    if prefer_egap { enchanted.or(plain) } else { plain.or(enchanted) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_and_which() {
        let n = Need { health: 10.0, absorption: 0.0, burning: false, fire_resistant: false };
        assert!(wanted(n, 12, true, false));
        assert!(!wanted(Need { health: 18.0, ..n }, 12, true, false));
        assert!(wanted(Need { health: 18.0, burning: true, ..n }, 12, true, false));
        assert!(!wanted(Need { health: 18.0, burning: true, fire_resistant: true, ..n }, 12, true, false));
        assert_eq!(pick(&[(2, true), (5, false)], true, false), Some(5));
        assert_eq!(pick(&[(2, true), (5, false)], true, true), Some(2));
        assert_eq!(pick(&[(2, true)], false, true), None);
    }
}
