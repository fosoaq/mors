//! Auto Nametag: puts the name tags of your hotbar on the mobs around you (so they don't
//! despawn): entities, range, renametag, priority.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_nametag";

pub fn info() -> Info {
    Info::new(ID, "Auto Nametag", Category::World, "Names nearby mobs with your name tags.")
        .setting(
            Setting::list("entities", "Mobs", &[])
                .of(crate::setting::Ids::Mobs)
                .help("Entity ids; empty: any mob but players."),
        )
        .setting(Setting::float("range", "Range", 4.0, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(Setting::bool("rename", "Rename named", false).help("Also mobs that already have a name."))
        .setting(Setting::int("delay", "Delay", 10, 0, 40).unit("ticks"))
}

#[derive(Default)]
pub struct State {
    pub wait: u32,
    pub done: Vec<u32>,
}
