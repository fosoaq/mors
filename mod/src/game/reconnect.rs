// Auto Reconnect, the game side: the server connected to last and the player's name, read when a
// connection ends, and the attempt the core plans. Added as `game::mors_reconnect`, a child of
// `game`, to read `remote` and the auto-reconnect's last server.
use crate::game::Game;
use ::mors::core::modules::auto_reconnect as ar;
use ::mors::core::runtime;
use horizon_client::reconnect::Retry;
use std::ops::ControlFlow;

/// The next attempt after a connection to a server ended, when Auto Reconnect is on; otherwise
/// the game's own auto-reconnect decides.
pub(in crate::game) fn after(game: &mut Game<'_>, reason: &str, key: Option<&str>) -> ControlFlow<Option<Retry>> {
    let s = runtime::with(|rt| ar::Settings::from(&rt.registry));
    if !s.enabled {
        return ControlFlow::Continue(());
    }
    let (Some(address), Some(name)) =
        (game.server_address().map(str::to_owned), game.remote.as_ref().map(|r| r.session.name.clone()))
    else {
        return ControlFlow::Continue(());
    };
    let now = std::time::Instant::now();
    match runtime::with(|rt| rt.modules.reconnect.ended(&s, &address, reason, key, now)) {
        Some(plan) => ControlFlow::Break(Some(Retry {
            address,
            name,
            lan: game.server_is_lan(),
            at: now + plan.delay,
            attempt: plan.attempt as usize,
        })),
        None => ControlFlow::Break(None),
    }
}

pub(in crate::game) fn joined() {
    runtime::with(|rt| rt.modules.reconnect.joined(std::time::Instant::now()));
}

pub(in crate::game) fn left() {
    runtime::with(|rt| rt.modules.reconnect.reset());
}
