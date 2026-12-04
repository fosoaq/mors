// Claim ESP, the game side: asks `/claims map` now and then, hides the answer and gives it to the
// module (core `claim_esp`). Added as `game::mors_claims`.
use crate::game::Game;
use ::mors::core::modules::claim_esp as ce;
use ::mors::core::registry::NoticeKind;
use ::mors::core::runtime;

/// Once a tick.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let (on, refresh) = runtime::with(|rt| (rt.registry.is_on(ce::ID), rt.registry.int(ce::ID, "refresh")));
    if !on {
        runtime::with(|rt| rt.modules.claim_esp.reset());
        return;
    }
    let Some(p) = game.player.as_ref() else { return };
    let at = ((p.position.x.floor() as i32) >> 4, (p.position.z.floor() as i32) >> 4);
    let dim = game.dim.id().to_owned();
    if !runtime::with(|rt| rt.modules.claim_esp.due(&dim, at, refresh)) {
        return;
    }
    runtime::with(|rt| rt.set_passthrough(true));
    game.handle_chat_input("/claims map");
    runtime::with(|rt| rt.set_passthrough(false));
}

/// A system message from the server: true when it is a line of the map's answer, which then does not show.
pub(in crate::game) fn incoming(text: &str, key: Option<&str>) -> bool {
    if !runtime::with(|rt| rt.registry.is_on(ce::ID)) {
        return false;
    }
    let (hide, unknown) = runtime::with(|rt| {
        let s = &mut rt.modules.claim_esp;
        let unknown = s.unknown(text, key);
        (s.feed(text) || unknown, unknown)
    });
    if unknown {
        runtime::with(|rt| {
            if let Some(i) = rt.registry.index(ce::ID) {
                rt.registry.set_on(i, false);
            }
            rt.registry.notify(NoticeKind::Warn, "Claim ESP: this server has no /claims");
        });
    }
    hide
}
