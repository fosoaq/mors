//! Anti Blind: the blinding effects taken off on this client.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anti_blind";
pub const EFFECTS: &[&str] = &["blindness", "darkness", "nausea"];

pub fn info() -> Info {
    Info::new(ID, "Anti Blind", Category::Render, "Takes blindness, darkness and nausea off your screen.")
        .setting(Setting::multi("effects", "Effects", EFFECTS, EFFECTS))
}
