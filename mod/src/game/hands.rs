// Hand modules, the game side: Fast Use, Fast Break, Auto Clicker, Trigger Bot. Added as
// `game::remote::mors_hands`, inside the server client's module, so the clicks are the mouse
// buttons' own (`remote_start_attack`, `remote_use`) and the dig's private state is in reach.
use crate::game::Game;
use ::mors::core::modules::{auto_bow, auto_clicker as ac, auto_weapon as aw, fast_break as fb, fast_use as fu, trigger_bot as tb};
use ::mors::core::runtime;

const PLAYER: &str = "minecraft:player";

fn attack_held(game: &Game<'_>) -> bool {
    game.agent_mouse_holds[0] || game.input_holds("key.attack")
}

fn charged(game: &Game<'_>) -> bool {
    game.hand_strength.scale(0.0, game.main_hand_attack_speed()) >= 1.0
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    if game.player.is_none() || !game.playing() {
        return;
    }
    fast_use(game);
    fast_break(game);
    bow(game);
    weapon(game);
    trigger(game);
    clicker(game);
}

/// Fast Use: the use key's repeat wait cut down.
fn fast_use(game: &mut Game<'_>) {
    let held = game.held().map(|s| s.item.to_string());
    let (on, cooldown, applies) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(fu::ID), r.int(fu::ID, "cooldown") as u32, fu::applies(r.list(fu::ID, "items"), held.as_deref()))
    });
    if on && applies && game.right && game.use_delay > cooldown {
        game.use_delay = cooldown;
    }
}

/// Fast Break: the dig ends early, and the next one starts at once.
fn fast_break(game: &mut Game<'_>) {
    let tool = game.held().is_some_and(|s| fb::tool(&s.item.to_string()));
    let (on, at, no_delay, only_tool) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(fb::ID), r.float(fb::ID, "break_at"), r.bool(fb::ID, "no_delay"), r.bool(fb::ID, "only_tool"))
    });
    if !on || game.creative || (only_tool && !tool) {
        return;
    }
    let Some(r) = game.remote.as_mut() else { return };
    if no_delay {
        r.destroy_delay = 0;
    }
    if r.is_destroying
        && let Some((pos, face, done)) = r.destroying
    {
        r.destroying = Some((pos, face, fb::progress(done, at)));
    }
}

/// Auto Bow: a drawn bow let go at the set draw.
fn bow(game: &mut Game<'_>) {
    let charge = runtime::with(|rt| rt.registry.is_on(auto_bow::ID).then(|| rt.registry.int(auto_bow::ID, "charge") as u32));
    let Some(charge) = charge else { return };
    let Some((slot, ticks)) = game.using else { return };
    let bow = game.stack_in(slot).is_some_and(|s| s.item.to_string() == "minecraft:bow");
    if bow && ticks >= charge {
        game.release_remote_use();
    }
}

/// Auto Weapon: the best weapon in the hand while the crosshair is on a mob and a hit may come
/// (the attack button, Trigger Bot or Auto Clicker).
fn weapon(game: &mut Game<'_>) {
    let (on, prefer, threshold, anti_break, auto) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(aw::ID),
            r.choice(aw::ID, "prefer"),
            r.int(aw::ID, "threshold"),
            r.bool(aw::ID, "anti_break"),
            r.is_on(tb::ID) || (r.is_on(ac::ID) && r.choice(ac::ID, "left") != "off"),
        )
    });
    if !on || game.using.is_some() || !(attack_held(game) || auto) {
        return;
    }
    let Some(pick) = game.crosshair_entity(true) else { return };
    if !matches!(pick.kind, crate::game::remote_vehicles::PickKind::Mob(_)) {
        return;
    }
    let weapons: Vec<aw::Weapon> = (0..9)
        .filter_map(|slot| {
            let s = game.stack_in(slot)?;
            let max = horizon_items::durability::stack_max_damage(game.items(), s);
            Some(aw::Weapon {
                slot,
                item: s.item.to_string(),
                sharpness: s.enchantment_level("minecraft:sharpness"),
                left: if max == 0 { 1.0 } else { max.saturating_sub(s.damage) as f32 / max as f32 },
            })
        })
        .collect();
    if let Some(slot) = aw::choose(&weapons, game.selected, prefer, threshold, anti_break) {
        game.selected = slot;
    }
}

/// Trigger Bot: the attack button, while the crosshair is on a target.
fn trigger(game: &mut Game<'_>) {
    let s = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(tb::ID),
            r.bool(tb::ID, "players"),
            r.bool(tb::ID, "hostile"),
            r.bool(tb::ID, "passive"),
            r.bool(tb::ID, "charge"),
            r.bool(tb::ID, "weapon_only"),
            r.bool(tb::ID, "crits"),
        )
    });
    let (on, players, hostile, passive, charge, weapon_only, crits) = s;
    if !on || game.hands_busy() || game.using.is_some() {
        return;
    }
    if weapon_only && !game.held().is_some_and(|st| {
        let i = st.item.to_string();
        i.ends_with("_sword") || i.ends_with("_axe") || i == "minecraft:mace" || i == "minecraft:trident"
    }) {
        return;
    }
    let Some(pick) = game.crosshair_entity(true) else { return };
    let crate::game::remote_vehicles::PickKind::Mob(i) = pick.kind else { return };
    let Some(m) = game.mobs.get(i) else { return };
    if m.removed || !m.alive() || m.extra.tame {
        return;
    }
    if m.kind.id == PLAYER && crate::game::mors_world::not_target(game, m.id) {
        return;
    }
    let wanted = if m.kind.id == PLAYER {
        let name = game.remote_player_name(m.id).map(str::to_owned);
        let uuid = game.remote_player_uuid(m.id).map(|u| format!("{u:032x}"));
        players && !name.is_some_and(|n| runtime::with(|rt| rt.registry.is_friend(&n, uuid.as_deref())))
    } else if m.is_enemy() {
        hostile
    } else {
        passive
    };
    if !wanted || (charge && !charged(game)) {
        return;
    }
    if crits && !game.critical_attack(game.hand_strength.scale(0.5, game.main_hand_attack_speed())) {
        return;
    }
    game.remote_start_attack();
}

/// Auto Clicker: each button pressed every so many ticks.
fn clicker(game: &mut Game<'_>) {
    let (on, left, left_delay, charge, right, right_delay) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(ac::ID),
            r.choice(ac::ID, "left"),
            r.int(ac::ID, "left_delay"),
            r.bool(ac::ID, "charge"),
            r.choice(ac::ID, "right"),
            r.int(ac::ID, "right_delay"),
        )
    });
    if !on {
        return;
    }
    let ready = !charge || charged(game);
    let (held_left, held_right) = (attack_held(game), game.right);
    let (click_left, click_right) = runtime::with(|rt| {
        let c = &mut rt.modules.clicker;
        (ac::due(&mut c.left, left, held_left, left_delay, ready), ac::due(&mut c.right, right, held_right, right_delay, true))
    });
    if click_left && !game.hands_busy() {
        game.remote_start_attack();
    }
    if click_right && game.using.is_none() {
        game.remote_use(mod_api::InteractionAttempt::Press);
    }
}
