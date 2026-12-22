//! Ghost Block: the blocks you place exist for you alone (the server never hears of them); a left
//! click takes one away (right click places, left click removes, sneak keeps it real, clear when
//! off).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "ghost_block";

pub fn info() -> Info {
    Info::new(ID, "Ghost Block", Category::World, "Places blocks that only exist for you.")
        .setting(Setting::bool("sneak_real", "Sneak places real ones", true))
        .setting(Setting::bool("break", "Left click removes", true))
        .setting(Setting::bool("clear", "Clear when off", true))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Ghosts standing: where, and the block that was there.
    pub ghosts: Vec<([i32; 3], u32)>,
    /// To write on the next tick: where, and the new state with the one there before it (none:
    /// back to what was there).
    #[allow(clippy::type_complexity, reason = "a one-off tuple shape; a named type would not read better")]
    pub pending: Vec<([i32; 3], Option<(u32, u32)>)>,
}
