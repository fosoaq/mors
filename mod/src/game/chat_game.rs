// Auto Chat Game, the game side: hears the server's chat lines and answers the games in them
// (core `auto_chat_game`). Added as `game::mors_chat_game`.
use crate::game::Game;
use ::mors::core::modules::auto_chat_game as cg;
use ::mors::core::runtime;

/// A system message from the server.
pub(in crate::game) fn heard(text: &str) {
    runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(cg::ID) {
            return;
        }
        let (math, retype, delay) = (r.bool(cg::ID, "math"), r.bool(cg::ID, "retype"), r.int(cg::ID, "delay"));
        let prefix = r.text(cg::ID, "prefix").to_owned();
        let salt =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64);
        rt.modules.auto_chat_game.heard(text, math, retype, delay, salt, &prefix);
    });
}

/// Once a tick: the answer, when its time has come.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let say = runtime::with(|rt| {
        if rt.registry.is_on(cg::ID) {
            rt.modules.auto_chat_game.tick()
        } else {
            rt.modules.auto_chat_game.reset();
            None
        }
    });
    if let Some(text) = say {
        let _ = game.send_chat(&text);
    }
}
