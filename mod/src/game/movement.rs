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
    if behind_screen(game) {
        let (jump, sneak, sprint) = runtime::with(|rt| {
            let r = &rt.registry;
            (r.bool(inventory_move::ID, "jump"), r.bool(inventory_move::ID, "sneak"), r.bool(inventory_move::ID, "sprint"))
        });
        let held = |a: Action| game.keys.held(a);
        keys.forward = held(Action::Forward);
        keys.backward = held(Action::Back);
        keys.left = held(Action::Left);
        keys.right = held(Action::Right);
        keys.jump = jump && held(Action::Jump);
        keys.shift = sneak && held(Action::Sneak);
        keys.sprint |= sprint && held(Action::Sprint) && keys.forward;
        keys.analog = None;
    }
    let (on, omni, water) =
        runtime::with(|rt| (rt.registry.is_on(sprint::ID), rt.registry.bool(sprint::ID, "omni"), rt.registry.bool(sprint::ID, "water")));
    let wet = game.player.as_ref().is_some_and(|p| p.fluids.was_touching_water);
    if on && (water || !wet) {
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
    // Anti AFK: the player's own keys end it; else its keys for this tick.
    crate::game::mors_afk::keys(&mut keys);
    // Kill Aura's critical hits: the jump, and the sprint held off as it falls (last of all).
    crate::game::remote::mors_combat::leap(&mut keys);
    keys
}

/// Inventory Move: a screen it walks behind is open (no text field taking the keys).
fn behind_screen(game: &Game<'_>) -> bool {
    let (on, screens) = runtime::with(|rt| (rt.registry.is_on(inventory_move::ID), rt.registry.choice(inventory_move::ID, "screens")));
    if !on || game.title.is_some() || game.dialog_open() || game.sign_edit.is_some() || game.book.is_some() {
        return false;
    }
    let inventory = matches!(game.screen, Screen::Inventory | Screen::Creative);
    let container = game.station.is_some();
    match screens {
        "inventory" => inventory,
        "containers" => inventory || container,
        _ => inventory || container || !matches!(game.screen, Screen::Playing | Screen::Chat | Screen::Dead | Screen::Win),
    }
}

/// Each tick behind a screen Inventory Move walks behind: the arrow keys turn the view.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    if game.player.is_none() || !behind_screen(game) {
        return;
    }
    let (arrows, speed) = runtime::with(|rt| (rt.registry.bool(inventory_move::ID, "arrows"), rt.registry.float(inventory_move::ID, "arrow_speed") as f32));
    if !arrows {
        return;
    }
    use winit::keyboard::KeyCode;
    let held = |k: KeyCode| f32::from(u8::from(game.physical_keys.contains(&k)));
    let yaw = held(KeyCode::ArrowRight) - held(KeyCode::ArrowLeft);
    let pitch = held(KeyCode::ArrowDown) - held(KeyCode::ArrowUp);
    if yaw != 0.0 || pitch != 0.0 {
        game.yaw += yaw * speed;
        game.pitch = (game.pitch + pitch * speed).clamp(-90.0, 90.0);
    }
}
