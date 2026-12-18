//! Anti Bed: string in your own cells, so no bed can be laid in them, and a bed already at your
//! head dug out (string over the head, in the upper body, at the feet; only in a hole; breaking a
//! bed at the head).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anti_bed";

pub fn info() -> Info {
    Info::new(ID, "Anti Bed", Category::Combat, "Fills your own cells with string against beds.")
        .setting(Setting::bool("top", "Over the head", false))
        .setting(Setting::bool("middle", "Upper body", true))
        .setting(Setting::bool("bottom", "Feet", false))
        .setting(Setting::bool("only_in_hole", "Only in a hole", true))
        .setting(Setting::bool("break", "Break beds", true).help("Digs out a bed laid at your head."))
}

/// Ticks a dig of a bed by hand takes (hardness 0.2) with some room.
pub const DIG_TICKS: u32 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The bed being dug and the ticks since its start.
    pub digging: Option<([i32; 3], u32)>,
}
