// Small player and server helpers, the game side: No Miss Cooldown, No Rotate, Message Aura,
// Pay All, Auto Login, Middle Click, and the player's state Speed Mine's hook reads. Added as
// `game::remote::mors_misc`, inside the server client's module.
use crate::game::Game;
use ::mors::core::modules::{auto_login as al, message_aura as ma, middle_click as mc, no_miss_cooldown, no_rotate, pay_all as pa, speed_mine};
use ::mors::core::runtime;
use horizon_protocol::packets::play::{self, Clientbound as C, Serverbound as S};

const PLAYER: &str = "minecraft:player";

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    login(game);
    if game.player.is_none() {
        return;
    }
    // No Rotate: the view the server's teleport turned, given back.
    if let Some((yaw, pitch)) = runtime::with(|rt| rt.modules.keep_look.take()) {
        game.yaw = yaw;
        game.pitch = pitch;
    }
    let body = game.player.as_ref().map(|p| speed_mine::Body {
        in_water: p.fluids.was_touching_water,
        aqua_affinity: game.armor[0].as_ref().is_some_and(|h| h.enchantment_level("minecraft:aqua_affinity") > 0),
        on_ground: p.ground.on_ground,
    });
    runtime::with(|rt| rt.modules.dig_body = body.unwrap_or_default());
    if runtime::with(|rt| rt.registry.is_on(no_miss_cooldown::ID)) {
        game.clicks.miss_time = 0;
    }
    aura(game);
    pay(game);
    middle(game);
}

/// A play packet before the game handles it.
pub(in crate::game) fn packet(game: &mut Game<'_>, packet: &play::Clientbound) {
    // The HUD's TPS: game time gained against the clock between the server's time updates.
    if let C::SetTime(t) = packet {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let gt = t.game_time as i64;
        runtime::with(|rt| {
            let m = &mut rt.modules;
            if let Some((g0, t0)) = m.tps_last
                && now > t0 + 200
            {
                let tps = ((gt - g0) as f32 / ((now - t0) as f32 / 1000.0)).clamp(0.0, 20.0);
                m.tps = Some(m.tps.map_or(tps, |old| old * 0.7 + tps * 0.3));
            }
            m.tps_last = Some((gt, now));
        });
    }
    if matches!(packet, C::PlayerPosition(_)) && game.player.is_some() && runtime::with(|rt| rt.registry.is_on(no_rotate::ID)) {
        let look = (game.yaw, game.pitch);
        runtime::with(|rt| rt.modules.keep_look = Some(look));
    }
}

fn say(game: &mut Game<'_>, line: &str) {
    let _ = game.send_chat(line);
}

fn friend(game: &Game<'_>, id: u32) -> bool {
    let name = game.remote_player_name(id).map(str::to_owned);
    let uuid = game.remote_player_uuid(id).map(|u| format!("{u:032x}"));
    name.is_some_and(|n| runtime::with(|rt| rt.registry.is_friend(&n, uuid.as_deref())))
}

fn aura(game: &mut Game<'_>) {
    let (on, message, command, skip_friends) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ma::ID), r.text(ma::ID, "message").to_owned(), r.text(ma::ID, "command").to_owned(), r.bool(ma::ID, "friends"))
    });
    if !on {
        runtime::with(|rt| rt.modules.message_aura.greeted.clear());
        return;
    }
    let me = game.player.as_ref().map(|p| p.entity_id as i64);
    let seen: Vec<(u32, String)> = game
        .mobs
        .iter()
        .filter(|m| !m.removed && m.kind.id == PLAYER && Some(m.id as i64) != me)
        .filter_map(|m| Some((m.id, game.remote_player_name(m.id)?.to_owned())))
        .collect();
    for (id, name) in seen {
        if (skip_friends && friend(game, id)) || crate::game::mors_world::is_bot(game, id) {
            continue;
        }
        let new = runtime::with(|rt| {
            let g = &mut rt.modules.message_aura.greeted;
            if g.contains(&name) {
                false
            } else {
                g.push(name.clone());
                true
            }
        });
        if new {
            say(game, &ma::line(&command, &name, &message));
            return;
        }
    }
}

fn pay(game: &mut Game<'_>) {
    let (on, amount, command, delay, skip_friends) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(pa::ID), r.text(pa::ID, "amount").trim().to_owned(), r.text(pa::ID, "command").trim().to_owned(), r.int(pa::ID, "delay") as u32, r.bool(pa::ID, "friends"))
    });
    if !on {
        runtime::with(|rt| rt.modules.pay_all.queue = None);
        return;
    }
    if runtime::with(|rt| rt.modules.pay_all.queue.is_none()) {
        let Some(r) = game.remote.as_ref() else { return };
        let own = r.profile_name.clone();
        let mut names: Vec<String> = r.tab_players.values().map(|p| p.name.clone()).filter(|n| *n != own).collect();
        if skip_friends {
            names.retain(|n| !runtime::with(|rt| rt.registry.is_friend(n, None)));
        }
        names.sort();
        runtime::with(|rt| rt.modules.pay_all.queue = Some(names));
    }
    let next = runtime::with(|rt| {
        let s = &mut rt.modules.pay_all;
        s.wait = s.wait.saturating_sub(1);
        if s.wait > 0 {
            return None;
        }
        let q = s.queue.as_mut()?;
        match q.pop() {
            Some(n) => {
                s.wait = delay;
                Some(Some(n))
            }
            None => Some(None),
        }
    });
    match next {
        Some(Some(name)) => say(game, &format!("{command} {name} {amount}")),
        Some(None) => runtime::with(|rt| {
            if let Some(i) = rt.registry.index(pa::ID) {
                rt.registry.set_on(i, false);
            }
            rt.modules.pay_all.queue = None;
        }),
        None => {}
    }
}

fn login(game: &mut Game<'_>) {
    let in_world = game.remote.is_some() && game.player.is_some();
    let due = runtime::with(|rt| {
        let s = &mut rt.modules.auto_login;
        if !in_world {
            s.joined = None;
            s.done = false;
            return false;
        }
        let t = s.joined.get_or_insert(0);
        *t = t.saturating_add(1);
        let r = &rt.registry;
        r.is_on(al::ID) && !s.done && *t >= r.int(al::ID, "delay") as u32
    });
    if !due {
        return;
    }
    let (password, command, only) = runtime::with(|rt| {
        let r = &rt.registry;
        rt.modules.auto_login.done = true;
        (r.text(al::ID, "password").to_owned(), r.text(al::ID, "command").trim().to_owned(), r.list(al::ID, "servers").to_vec())
    });
    // The password goes only to a server listed exactly, never to any other.
    let address = game.server_address().unwrap_or_default();
    if password.is_empty() || !al::allowed(&only, address) {
        return;
    }
    say(game, &format!("{command} {password}"));
}

fn middle(game: &mut Game<'_>) {
    let pressed = runtime::with(|rt| std::mem::take(&mut rt.modules.middle_pressed));
    let (on, befriend, air) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(mc::ID), r.bool(mc::ID, "friend"), r.choice(mc::ID, "air"))
    });
    if !on || !pressed || !game.playing() {
        return;
    }
    if let Some(pick) = game.crosshair_entity(true)
        && let crate::game::remote_vehicles::PickKind::Mob(i) = pick.kind
    {
        if befriend && game.mobs[i].kind.id == PLAYER {
            let id = game.mobs[i].id;
            let Some(name) = game.remote_player_name(id).map(str::to_owned) else { return };
            let uuid = game.remote_player_uuid(id).map(|u| format!("{u:032x}"));
            runtime::with(|rt| {
                let r = &mut rt.registry;
                if r.is_friend(&name, uuid.as_deref()) {
                    r.remove_friend(&name);
                    r.notify(::mors::core::registry::NoticeKind::Info, format!("{name} is no longer a friend"));
                } else {
                    r.add_friend(&name, uuid.as_deref());
                    r.notify(::mors::core::registry::NoticeKind::Good, format!("{name} is a friend"));
                }
            });
        }
        return;
    }
    if game.pick().is_some() {
        return;
    }
    let Some(item) = mc::item(air) else { return };
    let Some(slot) = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == item)) else { return };
    let before = game.selected;
    game.selected = slot;
    game.remote_send_carried();
    let seq = game.next_sequence();
    game.send(S::UseItem(play::UseItem { hand: 0, sequence: seq, yaw: game.yaw, pitch: game.pitch }));
    game.swing_arm();
    game.selected = before;
    game.remote_send_carried();
}
