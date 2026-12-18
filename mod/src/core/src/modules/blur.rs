//! Blur: the world blurred behind inventories, the chat and other screens (module menu,
//! strength, inventories, chat, other screens).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "blur";

pub fn info() -> Info {
    Info::new(ID, "Blur", Category::Render, "Blurs the world behind open screens.")
        .setting(
            Setting::bool("menu", "Module menu", true).help("The menu opened with its bind; also while Blur is off."),
        )
        .setting(Setting::float("radius", "Strength", 8.0, 1.0, 64.0, 1.0))
        .setting(Setting::bool("inventories", "Inventories", true).help("The inventory and every container."))
        .setting(Setting::bool("chat", "Chat", false))
        .setting(Setting::bool("other", "Other screens", true).help("Signs, books, the pause menu…"))
}

/// Which of Blur's options a screen falls under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Inventory,
    Chat,
    Other,
}

/// The option that blurs `kind`.
pub fn option(kind: Kind) -> &'static str {
    match kind {
        Kind::Inventory => "inventories",
        Kind::Chat => "chat",
        Kind::Other => "other",
    }
}
