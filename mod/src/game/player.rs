// Player and combat modules, the game side: Auto Totem, Auto Respawn. Added as `game::mors_player`.
use crate::game::{Game, Screen};
use ::mors::core::modules::{auto_respawn, auto_totem as at};
use ::mors::core::runtime;
use ::mors::core::NoticeKind;
use horizon_client::items::ItemStack;
use horizon_client::menu::Input;

/// The stack saves its holder: a totem, or any item with `death_protection`.
fn saves(game: &Game<'_>, stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|s| s.death_protection(game.items().get(&s.item)).is_some())
}

fn totems(game: &Game<'_>) -> Vec<bool> {
    (0..at::SLOTS).map(|i| saves(game, game.stack_in(i))).collect()
}

fn seen(game: &Game<'_>, totems: &[bool]) -> at::Seen {
    let (on, mode, limit, elytra, fall) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(at::ID), r.choice(at::ID, "mode"), r.int(at::ID, "health") as f32, r.bool(at::ID, "elytra"), r.bool(at::ID, "fall"))
    });
    let always = match mode {
        "strict" => true,
        "smart" => game.player.as_ref().is_some_and(|p| {
            at::danger(p.health.health(), limit, p.fall_flying, elytra, p.fall_distance, fall)
        }),
        _ => false,
    };
    at::Seen {
        on: on
            && game.player.is_some()
            && game.title.is_none()
            && game.screen != Screen::Win
            && game.screen != Screen::Dead
            && !game.creative
            && !game.spectator(),
        always,
        guarded: saves(game, game.offhand.as_ref()),
        empty: game.offhand.is_none(),
        spare: totems.contains(&true),
    }
}

/// A totem from the inventory into the off hand (the off hand key's SWAP click, button 40,
/// which every menu with the player's slots takes).
fn refill(game: &mut Game<'_>, totems: &[bool], after_use: bool) {
    let Some(slot) = at::spare(totems, game.selected) else { return };
    if !game.tweak_click(slot, 40, Input::Swap) {
        return;
    }
    runtime::with(|rt| {
        rt.modules.auto_totem.moved();
        if after_use && rt.registry.bool(at::ID, "report") {
            let left = totems.iter().filter(|t| **t).count() - 1;
            rt.registry.notify(NoticeKind::Warn, format!("Totem used: {left} left"));
        }
    });
}

/// Entity event 35 of entity `id`: a totem saved it. Ours, from the off hand: the next one
/// takes its place at once.
pub(in crate::game) fn popped(game: &mut Game<'_>, id: i32) {
    if game.player.as_ref().map(|p| p.entity_id) != Some(id) || !runtime::with(|rt| rt.registry.is_on(at::ID)) {
        return;
    }
    if saves(game, game.stack_in(game.selected)) {
        return;
    }
    // The server has used it up; its word of that is on the way.
    if saves(game, game.offhand.as_ref())
        && let Some(stack) = game.offhand.as_mut()
    {
        stack.count = stack.count.saturating_sub(1);
        if stack.count == 0 {
            game.offhand = None;
        }
    }
    let totems = totems(game);
    let seen = seen(game, &totems);
    let wants = runtime::with(|rt| {
        rt.modules.auto_totem.popped();
        rt.modules.auto_totem.wants(seen)
    });
    if wants {
        refill(game, &totems, true);
    } else if seen.on && !seen.guarded && !seen.spare {
        runtime::with(|rt| rt.registry.notify(NoticeKind::Bad, "Totem used: none left"));
    }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    // Auto Totem: a swap the server took back is done again; Always keeps the hand filled.
    let totems = totems(game);
    let seen = seen(game, &totems);
    if runtime::with(|rt| rt.modules.auto_totem.step(seen)) {
        refill(game, &totems, false);
    }

    // Auto Respawn.
    let dead = game.screen == Screen::Dead;
    let (on, delay, coords) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(auto_respawn::ID), r.int(auto_respawn::ID, "delay") as u32, r.bool(auto_respawn::ID, "coords"))
    });
    let (respawn, first) = runtime::with(|rt| {
        let t = &mut rt.modules.auto_respawn;
        let respawn = t.step(on, dead, delay);
        (respawn, t.just_died())
    });
    if first && on && coords {
        if let Some(p) = game.player.as_ref() {
            let (x, y, z) = (p.position.x.floor(), p.position.y.floor(), p.position.z.floor());
            runtime::with(|rt| rt.registry.notify(NoticeKind::Info, format!("Died at {x} {y} {z}")));
        }
    }
    if respawn {
        let _ = game.respawn_player();
    }
}
