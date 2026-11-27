// Render modules, the game side: Fullbright, Zoom. Added as `game::mors_render`.
use crate::game::Game;
use ::mors::core::modules::{fullbright, zoom};
use ::mors::core::runtime;

/// After the game set the renderer's fullbright (each tick): held on while the module is.
pub(in crate::game) fn fullbright(game: &mut Game<'_>) {
    if runtime::with(|rt| rt.registry.is_on(fullbright::ID))
        && let Some(r) = game.renderer.as_mut()
    {
        r.fullbright = true;
    }
}

/// The zoom asked while playing: the module's, unless another mod asked first.
pub(in crate::game) fn zoom(zoom: &mut Option<mod_api::Zoom>) {
    if zoom.is_some() {
        return;
    }
    let ask = runtime::with(|rt| {
        let r = &rt.registry;
        r.is_on(zoom::ID).then(|| zoom::request(r.float(zoom::ID, "factor"), r.bool(zoom::ID, "smooth"), r.float(zoom::ID, "turn")))
    });
    if let Some((factor, smooth, turn)) = ask {
        *zoom = Some(mod_api::Zoom { factor, smooth, turn });
    }
}
