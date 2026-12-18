//! Pay All: pays every player on the list the same amount, then turns off.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "pay_all";

pub fn info() -> Info {
    Info::new(ID, "Pay All", Category::Server, "Pays every online player an amount, then turns off.")
        .setting(Setting::text("amount", "Amount", "1"))
        .setting(Setting::text("command", "Command", "/pay"))
        .setting(
            Setting::int("delay", "Delay", 20, 0, 100).unit("ticks").help("Between payments (servers limit commands)."),
        )
        .setting(Setting::bool("friends", "Skip friends", false))
}

#[derive(Default)]
pub struct State {
    pub queue: Option<Vec<String>>,
    pub wait: u32,
}
