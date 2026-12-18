// Entity interaction modules, the game side: Auto Breed, Auto Shearer, Auto Nametag, Auto Mount.
// Added as `game::remote::mors_animals`, inside the server client's module: each is the game's
// own `Interact` packet with the main hand (the item it needs taken in the hotbar first).
use crate::game::Game;
use ::mors::core::modules::{auto_breed as ab, auto_mount as am, auto_nametag as an, auto_shearer as ash};
use ::mors::core::runtime;
use horizon_client::actions::Action;
use horizon_protocol::packets::Empty;
use horizon_protocol::packets::play::{self, Serverbound as S};

const PLAYER: &str = "minecraft:player";

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    if game.player.is_none() || game.remote.is_none() || !game.playing() || game.spectator() || game.using.is_some() {
        return;
    }
    let now = runtime::with(|rt| rt.modules.server_ticks);
    breed(game, now);
    shear(game, now);
    nametag(game);
    mount(game);
    flame(game, now);
}

/// Flamethrower: fire lit under a listed animal from a hotbar flint and steel every `interval`
/// ticks, and the fires put out (a dig of the fire block) a few ticks later.
fn flame(game: &mut Game<'_>, now: u64) {
    use ::mors::core::modules::flamethrower as ft;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ft::ID) && !r.panicked()).then(|| {
            (
                r.float(ft::ID, "distance"),
                r.list(ft::ID, "entities").to_vec(),
                r.bool(ft::ID, "babies"),
                r.bool(ft::ID, "put_out"),
                r.bool(ft::ID, "anti_break"),
                r.int(ft::ID, "interval") as u64,
                rt.modules.flamethrower.clone(),
            )
        })
    });
    let Some((distance, list, babies, put_out, anti_break, interval, mut st)) = o else { return };
    // Out with the fires lit a while ago.
    let fire = |game: &Game<'_>, p: [i32; 3]| {
        game.pack.assets.registry.state(game.world.block(p[0], p[1], p[2])).is_some_and(|s| s.name.ends_with("fire"))
    };
    let (old, keep): (Vec<_>, Vec<_>) = st.lit.into_iter().partition(|(_, t)| now >= t + 6);
    st.lit = keep;
    if put_out {
        for (p, _) in old {
            if fire(game, p) {
                let seq = game.next_sequence();
                game.send(S::PlayerAction(play::PlayerAction { action: 0, pos: p, direction: 1, sequence: seq }));
            }
        }
    }
    if now < st.last + interval {
        runtime::with(|rt| rt.modules.flamethrower = st);
        return;
    }
    let items = game.items();
    let slot = hotbar(game, |s| {
        &*s.item == "minecraft:flint_and_steel" && {
            let max = horizon_items::durability::stack_max_damage(items, s);
            !anti_break || max == 0 || max.saturating_sub(s.damage) > 2
        }
    });
    let Some(slot) = slot else {
        runtime::with(|rt| rt.modules.flamethrower = st);
        return;
    };
    let target = near(game, distance).into_iter().find(|(i, kind, _)| {
        let m = &game.mobs[*i];
        ft::wanted(&list, kind) && (babies || m.extra.age >= 0) && m.fire_ticks <= 0
    });
    if let Some((i, _, _)) = target {
        let m = &game.mobs[i];
        let feet = [m.position.x.floor() as i32, m.position.y.floor() as i32, m.position.z.floor() as i32];
        let under = [feet[0], feet[1] - 1, feet[2]];
        if game.res.facts().is_air(game.world.block(feet[0], feet[1], feet[2])) {
            let before = game.selected;
            game.selected = slot;
            game.remote_send_carried();
            let seq = game.next_sequence();
            game.send(S::UseItemOn(play::UseItemOn {
                hand: 0,
                pos: under,
                face: 1,
                cursor: [0.5, 1.0, 0.5],
                inside: false,
                world_border: false,
                sequence: seq,
            }));
            game.swing_arm();
            game.send(S::Punch(Empty));
            game.selected = before;
            game.remote_send_carried();
            st.lit.push((feet, now));
            st.last = now;
        }
    }
    runtime::with(|rt| rt.modules.flamethrower = st);
}

/// The mobs in reach: index into `game.mobs`, kind, distance from the eye.
fn near(game: &Game<'_>, range: f64) -> Vec<(usize, String, f64)> {
    let Some(eye) = game.eye_position() else { return Vec::new() };
    let me = game.player.as_ref().map(|p| p.entity_id as i64);
    let mut out: Vec<(usize, String, f64)> = game
        .mobs
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.removed && m.alive() && Some(m.id as i64) != me)
        .filter_map(|(i, m)| {
            let c = m.bounds().center();
            let d = ((c.x - eye[0]).powi(2) + (c.y - eye[1]).powi(2) + (c.z - eye[2]).powi(2)).sqrt();
            (d <= range).then(|| (i, m.kind.id.to_string(), d))
        })
        .collect();
    out.sort_by(|a, b| a.2.total_cmp(&b.2));
    out
}

fn hotbar(game: &Game<'_>, ok: impl Fn(&horizon_client::items::ItemStack) -> bool) -> Option<usize> {
    if game.stack_in(game.selected).is_some_and(&ok) {
        return Some(game.selected);
    }
    (0..9).find(|&i| game.stack_in(i).is_some_and(&ok))
}

/// A right click on mob `i` with the item in hotbar `slot`.
fn interact(game: &mut Game<'_>, i: usize, slot: usize) {
    game.selected = slot;
    game.remote_send_carried();
    let id = game.mobs[i].id as i32;
    let sneaking = game.keys.held(Action::Sneak);
    game.send(S::Interact(play::Interact { id, hand: 0, location: [0.0, 0.5, 0.0], secondary: sneaking }));
    game.swing_arm();
    game.send(S::Punch(Empty));
}

fn breed(game: &mut Game<'_>, now: u64) {
    let (on, list, range, delay) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ab::ID), r.list(ab::ID, "entities").to_vec(), r.float(ab::ID, "range"), r.int(ab::ID, "delay") as u32)
    });
    if !on
        || runtime::with(|rt| {
            let s = &mut rt.modules.auto_breed;
            s.wait = s.wait.saturating_sub(1);
            s.fed.retain(|(_, t)| now.saturating_sub(*t) < ab::COOLDOWN);
            s.wait > 0
        })
    {
        return;
    }
    for (i, kind, _) in near(game, range) {
        let m = &game.mobs[i];
        if m.extra.age < 0
            || !ab::wanted(&list, &kind)
            || runtime::with(|rt| rt.modules.auto_breed.fed.iter().any(|(id, _)| *id == m.id as u32))
        {
            continue;
        }
        let foods = ab::foods(&kind);
        let Some(slot) = hotbar(game, |s| foods.contains(&&*s.item)) else { continue };
        let id = m.id as u32;
        interact(game, i, slot);
        runtime::with(|rt| {
            rt.modules.auto_breed.fed.push((id, now));
            rt.modules.auto_breed.wait = delay;
        });
        return;
    }
}

fn shear(game: &mut Game<'_>, now: u64) {
    let (on, range, anti_break, delay) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ash::ID), r.float(ash::ID, "range"), r.bool(ash::ID, "anti_break"), r.int(ash::ID, "delay") as u32)
    });
    if !on
        || runtime::with(|rt| {
            let s = &mut rt.modules.auto_shearer;
            s.wait = s.wait.saturating_sub(1);
            s.sheared.retain(|(_, t)| now.saturating_sub(*t) < 40);
            s.wait > 0
        })
    {
        return;
    }
    let items = game.items();
    let Some(slot) = hotbar(game, |s| {
        let max = horizon_items::durability::stack_max_damage(items, s);
        &*s.item == "minecraft:shears" && (!anti_break || max == 0 || max.saturating_sub(s.damage) > 5)
    }) else {
        return;
    };
    for (i, kind, _) in near(game, range) {
        let m = &game.mobs[i];
        if kind != "minecraft:sheep"
            || m.extra.sheared
            || m.extra.age < 0
            || runtime::with(|rt| rt.modules.auto_shearer.sheared.iter().any(|(id, _)| *id == m.id as u32))
        {
            continue;
        }
        let id = m.id as u32;
        interact(game, i, slot);
        runtime::with(|rt| {
            rt.modules.auto_shearer.sheared.push((id, now));
            rt.modules.auto_shearer.wait = delay;
        });
        return;
    }
}

fn nametag(game: &mut Game<'_>) {
    let (on, list, range, rename, delay) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(an::ID),
            r.list(an::ID, "entities").to_vec(),
            r.float(an::ID, "range"),
            r.bool(an::ID, "rename"),
            r.int(an::ID, "delay") as u32,
        )
    });
    if !on
        || runtime::with(|rt| {
            let s = &mut rt.modules.auto_nametag;
            s.wait = s.wait.saturating_sub(1);
            s.wait > 0
        })
    {
        return;
    }
    // A name tag with a name (a blank one names nothing).
    let Some(slot) = hotbar(game, |s| &*s.item == "minecraft:name_tag" && s.custom_name().is_some()) else { return };
    for (i, kind, _) in near(game, range) {
        let m = &game.mobs[i];
        if kind == PLAYER
            || !ab::wanted(&list, &kind)
            || (!rename && m.custom_name.is_some())
            || runtime::with(|rt| rt.modules.auto_nametag.done.contains(&(m.id as u32)))
        {
            continue;
        }
        let id = m.id as u32;
        interact(game, i, slot);
        runtime::with(|rt| {
            rt.modules.auto_nametag.done.push(id);
            rt.modules.auto_nametag.wait = delay;
        });
        return;
    }
}

fn mount(game: &mut Game<'_>) {
    let (on, rides, range, not_sneaking) = runtime::with(|rt| {
        let r = &rt.registry;
        let rides: Vec<&'static str> = am::RIDES.iter().copied().filter(|x| r.has(am::ID, "rides", x)).collect();
        (r.is_on(am::ID), rides, r.float(am::ID, "range"), r.bool(am::ID, "not_sneaking"))
    });
    if !on || game.riding.is_some() || (not_sneaking && game.keys.held(Action::Sneak)) {
        return;
    }
    if runtime::with(|rt| {
        let w = &mut rt.modules.auto_mount.wait;
        *w = w.saturating_sub(1);
        *w > 0
    }) {
        return;
    }
    let target = near(game, range).into_iter().find(|(i, kind, _)| {
        let m = &game.mobs[*i];
        am::ride(kind).is_some_and(|r| rides.contains(&r)) && m.extra.age >= 0
    });
    if let Some((i, kind, _)) = target {
        // Anything held might be used on the ride instead (horses eat wheat, apples, sugar...):
        // an empty hand mounts.
        let _ = kind;
        if game.stack_in(game.selected).is_some() {
            let Some(free) = (0..9).find(|&j| game.stack_in(j).is_none()) else { return };
            game.selected = free;
            game.remote_send_carried();
        }
        let id = game.mobs[i].id as i32;
        game.send(S::Interact(play::Interact { id, hand: 0, location: [0.0, 0.5, 0.0], secondary: false }));
        runtime::with(|rt| rt.modules.auto_mount.wait = 20);
    }
}
