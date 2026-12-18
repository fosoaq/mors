//! Speed Mine: digs faster on the client's side (modifier; no slowdown in water or in the air).
//! Servers time digs themselves: a vanilla server refuses a block broken well before its own
//! clock (Fast Break's 0.7 rule).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "speed_mine";

pub fn info() -> Info {
    Info::new(ID, "Speed Mine", Category::World, "Digs faster, also under water and in the air.")
        .setting(Setting::float("modifier", "Modifier", 1.3, 1.0, 3.0, 0.05))
        .setting(Setting::bool("water", "No water slowdown", true))
        .setting(Setting::bool("air", "No air slowdown", true))
}

/// The player's state the hook needs (it can't read the game).
#[derive(Clone, Copy, Default)]
pub struct Body {
    pub in_water: bool,
    pub aqua_affinity: bool,
    pub on_ground: bool,
}

/// The dig speed after Speed Mine.
pub fn speed(original: f32, modifier: f32, b: Body, water: bool, air: bool) -> f32 {
    let mut s = original * modifier;
    if water && b.in_water && !b.aqua_affinity {
        s *= 5.0;
    }
    if air && !b.on_ground {
        s *= 5.0;
    }
    s
}
