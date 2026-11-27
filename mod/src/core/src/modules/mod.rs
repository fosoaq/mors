//! Every module: its description (settings, bind) and its decisions, free of game types. The
//! game side (`mod/src/game/`) reads the game for them and carries out what they decide.

pub mod anti_vanish;
pub mod auto_respawn;
pub mod auto_totem;
pub mod base_guard;
pub mod esp;
pub mod fullbright;
pub mod hud;
pub mod inventory_move;
pub mod nametags;
pub mod plugin_scan;
pub mod sprint;
pub mod staff;
pub mod tracers;
pub mod zoom;

use crate::module::Info;

/// Every module, in menu order.
pub fn all() -> Vec<Info> {
    vec![
        auto_totem::info(),
        sprint::info(),
        inventory_move::info(),
        auto_respawn::info(),
        esp::info(),
        tracers::info(),
        nametags::info(),
        fullbright::info(),
        zoom::info(),
        anti_vanish::info(),
        staff::info(),
        base_guard::info(),
        plugin_scan::info(),
        hud::info(),
    ]
}

/// What modules remember between ticks.
#[derive(Default)]
pub struct States {
    pub auto_totem: auto_totem::Keeper,
    pub auto_respawn: auto_respawn::Timer,
    pub anti_vanish: anti_vanish::State,
    /// The server already scanned on joining (On joining).
    pub plugin_scan_done: bool,
    pub staff: staff::Tracker,
    pub base_guard: base_guard::Guard,
    /// Ticks counted by the server modules' game side.
    pub server_ticks: u64,
}
