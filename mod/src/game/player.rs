// Player and combat modules, the game side: Auto Totem, Auto Respawn, Auto Tool, Sleep Walker. Added as `game::mors_player`.
use crate::game::{Game, Screen};
use ::mors::core::NoticeKind;
use ::mors::core::modules::{auto_respawn, auto_tool, auto_totem as at, sleep_walker};
use ::mors::core::runtime;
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
        (
            r.is_on(at::ID),
            r.choice(at::ID, "mode"),
            r.int(at::ID, "health") as f32,
            r.bool(at::ID, "elytra"),
            r.bool(at::ID, "fall"),
        )
    });
    let always = match mode {
        "strict" => true,
        "smart" => game
            .player
            .as_ref()
            .is_some_and(|p| at::danger(p.health.health(), limit, p.fall_flying, elytra, p.fall_distance, fall)),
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
    if !crate::game::mors_sort::tweak_click(game, slot, 40, Input::Swap) {
        return;
    }
    runtime::with(|rt| {
        rt.modules.auto_totem.moved();
        if after_use && rt.registry.bool(at::ID, "report") {
            let left = totems.iter().filter(|t| **t).count() - 1;
            rt.registry.notify(
                NoticeKind::Warn,
                ::mors::core::lang::trf("Totem used: {left} left", &[("left", &left.to_string())]),
            );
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
        runtime::with(|rt| {
            rt.registry.notify(NoticeKind::Bad, ::mors::core::lang::tr("Totem used: none left").into_owned())
        });
    }
}

/// Sleep Walker, at the start of a tick: a player the server has asleep stands up on this side
/// (`clearSleepingPos`): the bed no longer holds them still, the in-bed chat closes by itself.
pub(in crate::game) fn sleep_walker(game: &mut Game<'_>) {
    if game.sleeping.is_none() || !runtime::with(|rt| rt.registry.is_on(sleep_walker::ID)) {
        return;
    }
    game.sleeping = None;
    if let Some(p) = game.player.as_mut() {
        let _ = p.set_sleeping(false);
    }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    auto_tool(game);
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
            runtime::with(|rt| {
                rt.registry.notify(
                    NoticeKind::Info,
                    ::mors::core::lang::trf(
                        "Died at {x} {y} {z}",
                        &[("x", &x.to_string()), ("y", &y.to_string()), ("z", &z.to_string())],
                    ),
                )
            });
        }
    }
    if respawn {
        let _ = game.respawn_player();
    }
}

/// Auto Tool: while the attack key digs a block, the hotbar's fastest tool for it.
pub(in crate::game) fn auto_tool(game: &mut Game<'_>) {
    let (on, o, back, sneak_only) = runtime::with(|rt| {
        let r = &rt.registry;
        let prefer = match r.choice(auto_tool::ID, "prefer") {
            "silk_touch" => "silk_touch",
            "none" => "none",
            _ => "fortune",
        };
        let anti = if r.bool(auto_tool::ID, "anti_break") {
            r.int(auto_tool::ID, "anti_break_pct") as f32 / 100.0
        } else {
            0.0
        };
        (
            r.is_on(auto_tool::ID),
            auto_tool::Options { prefer, silk_ender: r.bool(auto_tool::ID, "silk_ender"), anti_break: anti },
            r.bool(auto_tool::ID, "switch_back"),
            r.bool(auto_tool::ID, "sneak_only"),
        )
    });
    let digging = on
        && game.player.is_some()
        && game.playing()
        && !game.creative
        && crate::game::mors_bus::attack_held(game)
        && (!sneak_only || game.keys.held(horizon_client::actions::Action::Sneak));
    let target = if digging { game.pick() } else { None };
    let Some(hit) = target else {
        if let Some(slot) = runtime::with(|rt| rt.modules.auto_tool.switched_from.take())
            && back
            && on
        {
            game.selected = slot;
        }
        return;
    };
    let registry = &game.pack.assets.registry;
    let Some(block) = registry.state(game.world.block(hit.pos[0], hit.pos[1], hit.pos[2])).map(|s| s.name.clone())
    else {
        return;
    };
    let tools: Vec<auto_tool::Tool> = (0..9)
        .map(|slot| {
            let stack = game.stack_in(slot);
            let speed = game.items().mining_speed(stack, &block);
            let left = stack.map_or(1.0, |s| {
                let max = horizon_items::durability::stack_max_damage(game.items(), s);
                if max == 0 { 1.0 } else { max.saturating_sub(s.damage) as f32 / max as f32 }
            });
            auto_tool::Tool {
                slot,
                speed,
                silk: stack.is_some_and(|s| s.enchantment_level("minecraft:silk_touch") > 0),
                fortune: stack.map_or(0, |s| s.enchantment_level("minecraft:fortune")),
                left,
            }
        })
        .collect();
    if let Some(slot) = auto_tool::choose(&o, &block, game.selected, &tools) {
        let from = game.selected;
        runtime::with(|rt| {
            rt.modules.auto_tool.switched_from.get_or_insert(from);
        });
        game.selected = slot;
    }
}
