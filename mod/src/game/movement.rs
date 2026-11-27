// Movement modules, the game side: Sprint. Added as `game::mors_movement`.
use crate::game::Game;
use ::mors::core::modules::sprint;
use ::mors::core::runtime;
use horizon_client::sprint::Keys;

/// The movement keys as they leave the input, for this tick.
pub(in crate::game) fn keys(game: &Game<'_>, mut keys: Keys) -> Keys {
    if game.player.is_none() {
        return keys;
    }
    let (on, omni) = runtime::with(|rt| (rt.registry.is_on(sprint::ID), rt.registry.bool(sprint::ID, "omni")));
    if on {
        let seen = sprint::Keys {
            forward: keys.forward,
            backward: keys.backward,
            left: keys.left,
            right: keys.right,
            sneak: keys.shift,
        };
        if sprint::sprint(seen, omni) {
            keys.sprint = true;
            keys.sprint_suppressed = false;
        }
    }
    keys
}
