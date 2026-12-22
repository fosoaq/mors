// Auto Reconnect, the game side: the server connected to last and the player's name, read when a
// connection ends, and the attempt the core plans. Added as `game::mors_reconnect`, a child of
// `game`, to read `remote` and the auto-reconnect's last server.
use crate::game::Game;
use ::mors::core::modules::auto_reconnect as ar;
use ::mors::core::runtime;
use horizon_hooks::Reconnect;
use std::ops::ControlFlow;

/// The next attempt after a connection to a server ended, when Auto Reconnect is on; otherwise
/// the game's own auto-reconnect decides.
pub(in crate::game) fn after(game: &mut Game<'_>, reason: &str, key: Option<&str>) -> ControlFlow<Option<Reconnect>> {
    let s = runtime::with(|rt| ar::Settings::from(&rt.registry));
    if !s.enabled {
        return ControlFlow::Continue(());
    }
    let (Some(address), Some(name)) =
        (game.last_server.address().map(str::to_owned), game.remote.as_ref().map(|r| r.session.name.clone()))
    else {
        return ControlFlow::Continue(());
    };
    let now = std::time::Instant::now();
    match runtime::with(|rt| rt.modules.reconnect.ended(&s, &address, reason, key, now)) {
        Some(plan) => {
            let attempt = plan.attempt as usize;
            // No limit (0) shows the count so far as the total.
            let attempts = if s.attempts > 0 { s.attempts as usize } else { attempt };
            ControlFlow::Break(Some(Reconnect {
                address,
                name,
                lan: game.last_server.lan(),
                at: now + plan.delay,
                attempt,
                attempts,
            }))
        }
        None => ControlFlow::Break(None),
    }
}

pub(in crate::game) fn joined() {
    runtime::with(|rt| rt.modules.reconnect.joined(std::time::Instant::now()));
}

pub(in crate::game) fn left() {
    runtime::with(|rt| rt.modules.reconnect.reset());
}
