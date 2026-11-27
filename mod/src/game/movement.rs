// Movement modules, the game side: Inventory Move, Sprint. Added as `game::mors_movement`.
use crate::game::{Game, Screen};
use ::mors::core::modules::{inventory_move, sprint};
use horizon_client::actions::Action;
use ::mors::core::runtime;
use horizon_client::sprint::Keys;

/// The movement keys as they leave the input, for this tick.
pub(in crate::game) fn keys(game: &Game<'_>, mut keys: Keys) -> Keys {
    if game.player.is_none() {
        return keys;
    }
    // Freecam: the keys move the camera, not the player.
    if crate::game::mors_camera::keys(&mut keys) {
        return keys;
    }
    // Inventory Move: the game holds the keys behind a screen but gives the player none.
    let (walk, jump) = runtime::with(|rt| (rt.registry.is_on(inventory_move::ID), rt.registry.bool(inventory_move::ID, "jump")));
    if walk
        && matches!(game.screen, Screen::Inventory | Screen::Creative)
        && game.title.is_none()
        && !game.dialog_open()
    {
        let held = |a: Action| game.keys.held(a);
        keys.forward = held(Action::Forward);
        keys.backward = held(Action::Back);
        keys.left = held(Action::Left);
        keys.right = held(Action::Right);
        keys.jump = jump && held(Action::Jump);
        keys.shift = false;
        keys.sprint |= held(Action::Sprint) && keys.forward;
        keys.analog = None;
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
    // Kill Aura's critical hits: the jump, and the sprint held off as it falls (last of all).
    crate::game::remote::mors_combat::leap(&mut keys);
    keys
}
