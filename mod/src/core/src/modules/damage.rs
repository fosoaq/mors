//! Damage: hurts you by the amount asked, once, then turns itself off. Hop: Criticals' hop by
//! packets, one move a tick, up the fall the amount needs (3 blocks are free) and down onto the
//! ground. Packets: a burst of tiny hops in one go (a server that takes one move a tick kicks for
//! it).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "damage";

pub fn info() -> Info {
    Info::new(ID, "Damage", Category::Player, "Hurts you by the amount asked, once.")
        .setting(Setting::int("amount", "Amount", 1, 1, 20).unit(" HP"))
        .setting(Setting::choice("mode", "Mode", &["hop", "packets"], "hop"))
}

/// The fall that deals `amount` (a fall hurts by its height less 3).
pub fn fall_for(amount: i64) -> f64 {
    amount as f64 + 3.0
}
