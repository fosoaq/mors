// Kill Aura and Auto Eat, the game side. Added as `game::remote::mors_combat`, inside the server
// client's own module, so Kill Aura attacks exactly as the left mouse button does on an entity
// (`remote_attack_entity`: the Attack packet, the sweep, the charge reset; then the swing) and Auto
// Eat eats as the right one does (`remote_use_item`). Every window is a server's client, single
// player too. Friends are never hit.
use crate::game::shield::OFFHAND_SLOT;
use crate::game::{Game, Screen};
use ::mors::core::modules::{auto_eat as ae, auto_gap as ag, kill_aura as ka};
use ::mors::core::runtime;
use horizon_client::first_person::Hand;
use horizon_protocol::packets::{
    Empty,
    play::{self, Serverbound as S},
};
use std::ops::ControlFlow;

const PLAYER: &str = "minecraft:player";

/// In a running world, whatever is open over it (a chest, the inventory, the chat…). Only the
/// pause menu and the screens like it ask for AFK.
pub(in crate::game) fn in_world(game: &Game<'_>, afk: bool) -> bool {
    game.title.is_none()
        && !game.pause
        && !matches!(game.screen, Screen::Dead | Screen::Win)
        && (afk || !game.screen.is_pause_screen())
        && !game.remote.as_ref().is_some_and(|r| r.level_load.is_active())
}

/// `pauses_game`: while Kill Aura hits in AFK mode, single player's world keeps running behind
/// the pause menu (as a server's does), so mobs come and get hit.
pub(in crate::game) fn pauses(game: &Game<'_>) -> ControlFlow<bool> {
    let s = runtime::with(|rt| ka::Settings::from(&rt.registry));
    if s.enabled && s.afk && game.player.is_some() { ControlFlow::Break(false) } else { ControlFlow::Continue(()) }
}

fn weapon(item: &str) -> bool {
    item.ends_with("_sword") || item.ends_with("_axe") || item == "minecraft:mace" || item == "minecraft:trident"
}

fn armed(game: &Game<'_>, s: &ka::Settings) -> bool {
    let held = game.held().map(|st| st.item.to_string());
    // A spear jabs along the view instead of hitting one entity.
    if held.as_deref().is_some_and(|i| horizon_client::spear::Kinetic::of(i).is_some()) {
        return false;
    }
    if s.weapon_only && !held.as_deref().is_some_and(weapon) {
        return false;
    }
    !game.spectator()
}

fn free(game: &Game<'_>) -> bool {
    !game.hands_busy() && game.using.is_none() && !game.cannot_attack_with_item(game.hand_strength.ticker, 0)
}

fn stance(game: &Game<'_>) -> ka::Stance {
    let Some(p) = game.player.as_ref() else { return ka::Stance::default() };
    let effect = |id: &str| game.potions.effects.get(id).is_some();
    ka::Stance {
        on_ground: p.ground.on_ground,
        barred: p.fluids.was_touching_water
            || p.on_climbable
            || p.flying
            || game.riding.is_some()
            || effect("blindness")
            || effect("levitation")
            || effect("slow_falling"),
    }
}

fn clear(game: &Game<'_>, eye: [f64; 3], to: [f64; 3]) -> bool {
    let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len < 1e-6 {
        return true;
    }
    if !(len <= 64.0) {
        return false;
    }
    let dir = [d[0] / len, d[1] / len, d[2] / len];
    game.clip_ray(eye, dir, len).is_none()
}

/// Any part of the box in sight: its nearest point, then a 3 × 5 × 3 grid a little inside it.
fn seen(game: &Game<'_>, eye: [f64; 3], min: [f64; 3], max: [f64; 3]) -> bool {
    let inside = |a: usize, f: f64| {
        let pad = ((max[a] - min[a]) * 0.1).min(0.05);
        min[a] + pad + (max[a] - min[a] - 2.0 * pad) * f
    };
    let near: [f64; 3] = std::array::from_fn(|a| eye[a].clamp(inside(a, 0.0), inside(a, 1.0)));
    if clear(game, eye, near) {
        return true;
    }
    const XZ: [f64; 3] = [0.0, 0.5, 1.0];
    const Y: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
    Y.iter().any(|&fy| {
        XZ.iter().any(|&fx| XZ.iter().any(|&fz| clear(game, eye, [inside(0, fx), inside(1, fy), inside(2, fz)])))
    })
}

fn around(game: &Game<'_>, eye: [f64; 3], s: &ka::Settings) -> Vec<(ka::Target, [f64; 3], bool)> {
    let look = horizon_client::gizmos::view_vector(game.pitch, game.yaw);
    let crosshair = game.crosshair_entity(true).map(|p| p.id as i64);
    let axe_held = game.held().is_some_and(|st| st.item.ends_with("_axe"));
    let has_axe = axe_held || (0..9).any(|slot| game.stack_in(slot).is_some_and(|st| st.item.ends_with("_axe")));
    let me = game.player.as_ref().map(|p| p.entity_id);
    let camera = game.remote_camera_id();
    let far = f64::from(ka::RANGE_MAX) + 4.0;
    let mut out = Vec::new();
    for m in &game.mobs {
        if m.removed || !m.alive() || Some(m.id) == game.riding || Some(m.id) == camera {
            continue;
        }
        if me.is_some_and(|me| me as i64 == m.id as i64) {
            continue;
        }
        let kind = if m.kind.id == PLAYER {
            ka::Kind::Player
        } else if m.is_enemy() {
            ka::Kind::Hostile
        } else {
            ka::Kind::Passive
        };
        if !s.wants(kind) {
            continue;
        }
        if kind == ka::Kind::Player && crate::game::mors_world::not_target(game, m.id) {
            continue;
        }
        if kind == ka::Kind::Player {
            let name = game.remote_player_name(m.id).map(str::to_owned);
            let uuid = game.remote_player_uuid(m.id).map(|u| format!("{u:032x}"));
            if name.is_some_and(|n| runtime::with(|rt| rt.registry.is_friend(&n, uuid.as_deref()))) {
                continue;
            }
        }
        let (lo, hi) = (m.bounds().min_position(), m.bounds().max_position());
        let (min, max) = ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]);
        let distance = ka::box_distance(eye, min, max);
        if distance > far {
            continue;
        }
        let aim = ka::closest_point(eye, min, max);
        let visible = distance <= f64::from(s.range) && (s.walls || seen(game, eye, min, max));
        let to = [aim[0] - eye[0], aim[1] - eye[1], aim[2] - eye[2]];
        let len = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt().max(1e-9);
        let cos = (to[0] * look[0] + to[1] * look[1] + to[2] * look[2]) / len;
        let blocking =
            kind == ka::Kind::Player && m.extra.use_animation == horizon_core::use_animation::UseAnimation::Block;
        let blocked = blocking && !(axe_held || (s.break_shield && has_axe));
        out.push((
            ka::Target {
                id: m.id,
                kind,
                distance,
                visible,
                hurt: m.hurt_time > 0,
                angle: cos.clamp(-1.0, 1.0).acos().to_degrees() as f32,
                health: m.health,
                named: m.custom_name.is_some(),
                baby: m.extra.age < 0,
                tamed: m.extra.tame,
                shielded: blocked,
                looked_at: crosshair == Some(m.id as i64),
            },
            aim,
            blocking,
        ));
    }
    out
}

fn bullets(game: &Game<'_>, eye: [f64; 3], s: &ka::Settings) -> Vec<(ka::Bullet, [f64; 3])> {
    if !s.bullets {
        return Vec::new();
    }
    let mut out = Vec::new();
    for p in &game.creatures.projectiles {
        let shulkers = matches!(p.kind, horizon_client::projectiles::ProjectileKind::ShulkerBullet { .. });
        if !shulkers || p.id == 0 || p.stuck {
            continue;
        }
        let (lo, hi) = (p.bounds().min_position(), p.bounds().max_position());
        let (min, max) = ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]);
        let v = [p.velocity.x, p.velocity.y, p.velocity.z];
        let distance = ka::bullet_distance(eye, min, max, v);
        if distance > f64::from(s.range) {
            continue;
        }
        let visible = s.walls || seen(game, eye, min, max);
        let middle = std::array::from_fn(|a| (min[a] + max[a]) / 2.0);
        out.push((ka::Bullet { id: p.id, distance, visible }, middle));
    }
    out
}

/// The blow on entity `id`: the look first when aiming, then as the crosshair strikes one.
fn strike(game: &mut Game<'_>, id: u32, distance: f64, aim: Option<([f64; 3], bool, f32)>) {
    if let Some((to, silent, jitter)) = aim {
        face(game, to, silent, jitter);
    }
    if !game.remote_attack_entity(id as i32, distance) {
        return;
    }
    game.swing_arm();
    game.send(S::Punch(Empty));
}

/// The look turned to `to` and told to the server at once, before the blow; `silent`: only the
/// server's look turns (`mors_crits::set_look`), the player's own comes back with the next move.
fn face(game: &mut Game<'_>, to: [f64; 3], silent: bool, jitter: f32) {
    let Some(eye) = game.eye_position() else { return };
    let salt = runtime::with(|rt| {
        rt.modules.kill_aura.aim_tick = rt.modules.kill_aura.aim_tick.wrapping_add(1);
        rt.modules.kill_aura.aim_tick
    });
    let (yaw, pitch) = ka::look_at(eye, to);
    let (yaw, pitch) = ka::with_jitter(yaw, pitch, jitter, salt);
    let (yaw, pitch) = (ka::unwrap_yaw(game.yaw, yaw), pitch.clamp(-90.0, 90.0));
    if silent {
        crate::game::remote::mors_crits::set_look(yaw, pitch);
    } else {
        game.yaw = yaw;
        game.pitch = pitch;
    }
    let on_ground = game.player.as_ref().is_some_and(|p| p.ground.on_ground);
    game.send(S::MovePlayerRot(play::MovePlayerRot { yaw, pitch, flags: u8::from(on_ground) }));
}

/// Auto switch: the best weapon (or axe for `shield_break`) while fighting, the slot before back after.
fn switch(game: &mut Game<'_>, s: &ka::Settings, fighting: bool, target_blocking: bool) {
    if !s.enabled || (!s.auto_switch && !(s.break_shield && target_blocking)) {
        runtime::with(|rt| rt.modules.kill_aura.switched_from = None);
        return;
    }
    let from = runtime::with(|rt| rt.modules.kill_aura.switched_from);
    if fighting {
        let bar: Vec<Option<String>> = (0..9).map(|slot| game.stack_in(slot).map(|st| st.item.to_string())).collect();
        if s.break_shield && target_blocking {
            if let Some(axe) = ka::best_axe(&bar) {
                if axe != game.selected {
                    let selected = game.selected;
                    runtime::with(|rt| {
                        rt.modules.kill_aura.switched_from.get_or_insert(selected);
                    });
                    game.selected = axe;
                }
                return;
            }
        }
        if s.auto_switch
            && let Some(best) = ka::best_weapon(&bar)
            && best != game.selected
            && !bar[game.selected].as_deref().is_some_and(weapon)
        {
            let selected = game.selected;
            runtime::with(|rt| {
                rt.modules.kill_aura.switched_from.get_or_insert(selected);
            });
            game.selected = best;
        }
    } else if let Some(back) = from {
        runtime::with(|rt| rt.modules.kill_aura.switched_from = None);
        if s.swap_back && game.using.is_none() {
            game.selected = back;
        }
    }
}

fn aura(game: &mut Game<'_>) {
    let s = runtime::with(|rt| ka::Settings::from(&rt.registry));
    let paused = (s.pause_use && game.using.is_some())
        || (s.pause_mining && game.mining.is_some())
        || (s.pause_inventory
            && (game.station.is_some() || matches!(game.screen, Screen::Inventory | Screen::Creative)))
        || (s.only_click && !(game.playing() && crate::game::mors_bus::attack_held(game)));
    let active = s.enabled && !paused && in_world(game, s.afk) && game.player.is_some();
    let eye = game.eye_position().filter(|_| active);
    let targets = eye.map_or_else(Vec::new, |eye| around(game, eye, &s));
    let last = runtime::with(|rt| rt.modules.kill_aura.striker.last);
    let plain: Vec<ka::Target> = targets.iter().map(|(t, _, _)| *t).collect();
    let target = runtime::with(|rt| ka::choose_patient(&s, last, &plain, &mut rt.modules.kill_aura.waited));
    let near = ka::in_reach(&s, &plain);
    let gathered = runtime::with(|rt| rt.modules.kill_aura.gather.step(s.group, near));
    let target = target.filter(|_| gathered);
    let target_blocking = target.and_then(|id| targets.iter().find(|(t, _, _)| t.id == id)).is_some_and(|(_, _, b)| *b);
    switch(
        game,
        &s,
        active && target.is_some() || runtime::with(|rt| rt.modules.kill_aura.fight.on()) && active,
        target_blocking,
    );
    if s.rotate == ka::Rotate::Always
        && let Some((_, aim, _)) = target.and_then(|id| targets.iter().find(|(t, _, _)| t.id == id))
    {
        face(game, *aim, s.silent, s.jitter);
    }
    let armed = armed(game, &s);
    let mut struck = false;
    if let Some(eye) = eye.filter(|_| armed) {
        let flying = bullets(game, eye, &s);
        let around: Vec<ka::Bullet> = flying.iter().map(|(b, _)| *b).collect();
        for id in runtime::with(|rt| rt.modules.kill_aura.bullets.step(&s, &around)) {
            if let Some((b, middle)) = flying.iter().find(|(b, _)| b.id == id) {
                strike(game, id, b.distance, (s.rotate != ka::Rotate::None).then_some((*middle, s.silent, s.jitter)));
                runtime::with(|rt| rt.modules.kill_aura.bullets.hit(id));
                struck = true;
            }
        }
    }
    let speed = game.main_hand_attack_speed();
    let hands = armed && free(game);
    let critical = !s.crits || game.critical_attack(game.hand_strength.scale(0.5, speed));
    let ready =
        hands && critical && target.is_some() && !struck && game.hand_strength.scale(0.0, speed) >= s.cooldown_min;
    let act = runtime::with(|rt| {
        rt.modules.kill_aura.striker.step(ka::Seen { active, ready, now: s.crits, parried: struck, target })
    });
    if let ka::Act::Attack(id) = act
        && let Some((t, aim, _)) = targets.iter().find(|(t, _, _)| t.id == id)
    {
        strike(game, id, t.distance, (s.rotate != ka::Rotate::None).then_some((*aim, s.silent, s.jitter)));
        struck = true;
        for other in ka::others(&s, id, &plain) {
            if let Some((t, _, _)) = targets.iter().find(|(t, _, _)| t.id == other) {
                strike(game, other, t.distance, None);
            }
        }
    }
    let near = active && armed && gathered && ka::choose(&s, last, &plain, true).is_some();
    let stance = stance(game);
    let leap = ka::leap(&s, near && hands, stance, |t| game.hand_strength.scale(t, speed) >= 1.0);
    runtime::with(|rt| {
        let st = &mut rt.modules.kill_aura;
        st.leap = leap;
        st.fight.step(active, struck, near && !(s.crits && stance.barred));
    });
}

/// The keys, last of all: a critical hit's jump, the sprint held off as it falls.
pub(in crate::game) fn leap(keys: &mut horizon_client::sprint::Keys) {
    let leap = runtime::with(|rt| rt.modules.kill_aura.leap);
    keys.jump |= leap.jump;
    if leap.no_sprint {
        keys.sprint = false;
        keys.sprint_suppressed = true;
    }
}

/// The foods in the hotbar and the off hand.
fn foods(game: &Game<'_>) -> Vec<ae::Food> {
    (0..ae::HOTBAR)
        .chain([OFFHAND_SLOT])
        .filter_map(|slot| {
            let stack = game.stack_in(slot)?;
            let (nutrition, saturation) =
                horizon_client::item_sync::food(stack, game.items().get(&stack.item).and_then(|i| i.food))?;
            let slot = if slot == OFFHAND_SLOT { ae::OFFHAND } else { slot };
            Some(ae::Food { slot, item: stack.item.to_string(), nutrition, saturation })
        })
        .collect()
}

/// Auto Gap: the golden apple to eat now, if one is wanted.
fn gap(game: &Game<'_>) -> Option<usize> {
    let (on, below, egap, prefer, fire, absorption) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(ag::ID),
            r.int(ag::ID, "health"),
            r.bool(ag::ID, "egap"),
            r.bool(ag::ID, "prefer_egap"),
            r.bool(ag::ID, "fire"),
            r.bool(ag::ID, "absorption"),
        )
    });
    let p = game.player.as_ref().filter(|_| on)?;
    let need = ag::Need {
        health: p.health.health(),
        absorption: p.health.absorption(),
        burning: p.fire_ticks > 0,
        fire_resistant: game.potions.effects.get("fire_resistance").is_some(),
    };
    if !ag::wanted(need, below, fire, absorption) {
        return None;
    }
    let apples: Vec<(usize, bool)> = (0..ae::HOTBAR)
        .chain([OFFHAND_SLOT])
        .filter_map(|slot| {
            let item = game.stack_in(slot)?.item.to_string();
            let slot = if slot == OFFHAND_SLOT { ae::OFFHAND } else { slot };
            match item.as_str() {
                "minecraft:golden_apple" => Some((slot, false)),
                "minecraft:enchanted_golden_apple" => Some((slot, true)),
                _ => None,
            }
        })
        .collect();
    ag::pick(&apples, egap, prefer)
}

fn eat(game: &mut Game<'_>) {
    let (s, fight) = runtime::with(|rt| (ae::Settings::from(&rt.registry), rt.modules.kill_aura.fight.on()));
    let apple = if game.creative || game.spectator() || !in_world(game, true) { None } else { gap(game) };
    let on = (s.enabled || apple.is_some())
        && game.player.is_some()
        && in_world(game, true)
        && (apple.is_some() || !(s.peace && fight))
        && !game.creative
        && !game.spectator();
    let food = game.remote.as_ref().map_or(ae::FOOD_MAX, |r| r.health.1);
    let pick = if apple.is_some() {
        apple
    } else if on && food < ae::FOOD_MAX {
        ae::pick(&s, food, game.player.as_ref().map_or(20.0, |p| p.health.health()), game.selected, &foods(game))
    } else {
        None
    };
    let free = game.using.is_none() && !game.hands_busy() && !game.right;
    let limit = u32::try_from(game.use_duration).unwrap_or(0) + ae::EAT_SLACK;
    let using = game.using;
    if let Some(slot) = runtime::with(|rt| rt.modules.auto_eat.step(on, pick, free, using, limit)) {
        bite(game, slot);
    }
    let (selected, using) = (game.selected, game.using.is_some());
    if let Some(back) = runtime::with(|rt| rt.modules.auto_eat.back(selected, using)) {
        game.selected = back;
    }
}

fn bite(game: &mut Game<'_>, slot: usize) {
    let hand = if slot == ae::OFFHAND { Hand::Off } else { Hand::Main };
    if hand == Hand::Main && slot != game.selected {
        let from = game.selected;
        runtime::with(|rt| rt.modules.auto_eat.switched(slot, from));
        game.selected = slot;
    }
    if game.remote_use_item(hand) {
        game.heights.item_used(hand);
    }
    let used = if hand == Hand::Off { OFFHAND_SLOT } else { slot };
    if game.using.is_some_and(|(s, _)| s == used) {
        runtime::with(|rt| rt.modules.auto_eat.started(slot));
    }
}

/// `release_remote_use`: the use button is up, but the bite Auto Eat started goes on.
pub(in crate::game) fn release(game: &Game<'_>) -> ControlFlow<()> {
    let ours = game.using.is_some_and(|(slot, _)| {
        (slot == OFFHAND_SLOT || slot == game.selected) && runtime::with(|rt| rt.modules.auto_eat.holds(slot))
    });
    if ours { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    if game.remote.is_none() {
        return;
    }
    aura(game);
    crystal(game);
    anchor(game);
    bed(game);
    eat(game);
}

/// Hitboxes: the ids whose boxes the crosshair's pick grows (`mixins/hitboxes.rs`), each tick.
pub(in crate::game) fn hitboxes(game: &Game<'_>) {
    use ::mors::core::modules::hitboxes as hb;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        let held = game.held().and_then(|st| hb::weapon_kind(&st.item));
        let armed = !r.bool(hb::ID, "weapon_only") || held.is_some_and(|w| r.has(hb::ID, "weapons", w));
        (r.is_on(hb::ID) && !r.panicked() && armed).then(|| {
            (
                r.float(hb::ID, "expand"),
                r.bool(hb::ID, "players"),
                r.bool(hb::ID, "hostile"),
                r.bool(hb::ID, "passive"),
                r.bool(hb::ID, "ignore_friends"),
            )
        })
    });
    let mut grown = Vec::new();
    let mut expand = 0.0;
    if let Some((e, players, hostile, passive, friends)) = o {
        expand = e;
        let me = game.player.as_ref().map(|p| p.entity_id as i64);
        for m in &game.mobs {
            if m.removed || Some(m.id as i64) == me {
                continue;
            }
            let wanted = if m.kind.id == PLAYER {
                players
                    && !crate::game::mors_world::not_target(game, m.id)
                    && !(friends
                        && game.remote_player_name(m.id).is_some_and(|n| {
                            let uuid = game.remote_player_uuid(m.id).map(|u| format!("{u:032x}"));
                            runtime::with(|rt| rt.registry.is_friend(n, uuid.as_deref()))
                        }))
            } else if m.is_enemy() {
                hostile
            } else {
                passive
            };
            if wanted {
                grown.push(m.id);
            }
        }
        grown.sort_unstable();
    }
    runtime::with(|rt| rt.modules.hitboxes = hb::State { expand, grown });
}

/// Hitboxes: `Game::mob_hit_within` as the game does it, with the grown boxes; None while no box
/// grows (the game's own pick then runs).
pub(in crate::game) fn hitbox_pick(game: &Game<'_>, reach: f64) -> Option<Option<(usize, f64, [f64; 3])>> {
    use ::mors::core::modules::no_mining_trace as nmt;
    use horizon_core::geometry::Vec3;
    // No Mining Trace: the mobs it passes through aren't met at all.
    let held = game.held().map(|st| st.item.to_string());
    let trace = runtime::try_with(|rt| {
        let r = &rt.registry;
        (r.is_on(nmt::ID) && !r.panicked()).then(|| (r.bool(nmt::ID, "pickaxe"), r.list(nmt::ID, "keep").to_vec()))
    })
    .flatten()
    .filter(|(pickaxe, _)| !pickaxe || held.as_deref().is_some_and(|h| h.ends_with("_pickaxe")));
    let grown = runtime::try_with(|rt| {
        (rt.modules.hitboxes.expand > 0.0 && !rt.modules.hitboxes.grown.is_empty())
            .then(|| (rt.modules.hitboxes.expand, rt.modules.hitboxes.grown.clone()))
    })
    .flatten()
    .or_else(|| trace.is_some().then(|| (0.0, Vec::new())))?;
    let Some((eye, dir)) = game.aim() else { return Some(None) };
    let skipped = [game.riding, game.remote_camera_id()];
    let mut best: Option<(usize, f64, [f64; 3])> = None;
    for (i, m) in game.mobs.iter().enumerate() {
        if m.removed || m.extra.spectator || skipped.contains(&Some(m.id)) {
            continue;
        }
        if let Some((pickaxe, keep)) = &trace
            && nmt::passes(*pickaxe, keep, held.as_deref(), &m.kind.id)
        {
            continue;
        }
        let mut b = m.bounds();
        if grown.0 > 0.0 && grown.1.binary_search(&m.id).is_ok() {
            b = b.inflate(Vec3::new(grown.0, grown.0, grown.0));
        }
        if let Some(t) = crate::game::ray_box(eye, dir, reach, b)
            && best.is_none_or(|x| t < x.1)
        {
            let point = Vec3::new(eye[0] + dir[0] * t, eye[1] + dir[1] * t, eye[2] + dir[2] * t);
            best = Some((i, t, crate::game::hand::interact_location(point, m.position)));
        }
    }
    Some(best)
}

/// Crystal Aura: the nearest enemy in range; crystals near it blown up, new ones placed on the
/// obsidian or bedrock where they hurt it most and the player least.
fn crystal(game: &mut Game<'_>) {
    use ::mors::core::modules::crystal_aura as ca;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ca::ID) && !r.panicked()).then(|| {
            (
                [r.float(ca::ID, "target_range"), r.float(ca::ID, "place_range"), r.float(ca::ID, "break_range")],
                [r.float(ca::ID, "min_damage"), r.float(ca::ID, "max_self")],
                r.bool(ca::ID, "anti_suicide"),
                [r.int(ca::ID, "place_delay") as u32, r.int(ca::ID, "break_delay") as u32],
                [
                    r.bool(ca::ID, "auto_switch"),
                    r.bool(ca::ID, "rotate"),
                    r.bool(ca::ID, "players"),
                    r.bool(ca::ID, "mobs"),
                    r.bool(ca::ID, "pause_eat"),
                ],
            )
        })
    });
    let Some((
        [target_range, place_range, break_range],
        [min_damage, max_self],
        anti_suicide,
        [place_delay, break_delay],
        [auto_switch, rotate, players, mobs, pause_eat],
    )) = o
    else {
        return;
    };
    let (mut wait_place, mut wait_break) = runtime::with(|rt| rt.modules.crystal_wait);
    wait_place = wait_place.saturating_sub(1);
    wait_break = wait_break.saturating_sub(1);
    let done = |p: u32, b: u32| runtime::with(|rt| rt.modules.crystal_wait = (p, b));
    if !in_world(game, true) || (pause_eat && game.using.is_some()) {
        done(wait_place, wait_break);
        return;
    }
    let (Some(eye), Some(me)) = (
        game.eye_position(),
        game.player.as_ref().map(|p| {
            (
                p.entity_id as i64,
                [p.position.x, p.position.y, p.position.z],
                f64::from(p.health.health() + p.health.absorption()),
            )
        }),
    ) else {
        return;
    };
    let (my_id, my_feet, health) = me;
    let dist =
        |a: [f64; 3], b: [f64; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    // The target: the nearest enemy.
    let target = game
        .mobs
        .iter()
        .filter(|m| !m.removed && m.alive() && m.id as i64 != my_id)
        .filter(|m| {
            if m.kind.id == PLAYER {
                players
                    && !crate::game::mors_world::not_target(game, m.id)
                    && !game.remote_player_name(m.id).is_some_and(|n| {
                        let uuid = game.remote_player_uuid(m.id).map(|u| format!("{u:032x}"));
                        runtime::with(|rt| rt.registry.is_friend(n, uuid.as_deref()))
                    })
            } else {
                mobs && m.is_enemy()
            }
        })
        .map(|m| (m.id, [m.position.x, m.position.y, m.position.z], m.bounds()))
        .filter(|(_, p, _)| dist(*p, my_feet) <= target_range)
        .min_by(|a, b| dist(a.1, my_feet).total_cmp(&dist(b.1, my_feet)));
    let Some((_, target_feet, target_box)) = target else {
        done(wait_place, wait_break);
        return;
    };
    let (lo, hi) = (target_box.min_position(), target_box.max_position());
    let my_box = game.player.as_ref().map(|p| (p.bounds().min_position(), p.bounds().max_position()));
    let Some((mlo, mhi)) = my_box else { return };
    let tbox = ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]);
    let mbox = ([mlo.x, mlo.y, mlo.z], [mhi.x, mhi.y, mhi.z]);
    // The player's own armor against a blast: points, toughness and the EPF of blast protection
    // (2 a level) and protection (1 a level).
    let (armor, toughness) = game.player.as_mut().map_or((0.0, 0.0), |p| {
        (p.attribute("minecraft:armor").unwrap_or(0.0), p.attribute("minecraft:armor_toughness").unwrap_or(0.0))
    });
    let epf: f64 = game
        .armor
        .iter()
        .flatten()
        .map(|a| {
            f64::from(
                a.enchantment_level("minecraft:blast_protection") * 2 + a.enchantment_level("minecraft:protection"),
            )
        })
        .sum();
    let resisted = game.potions.effects.get("resistance").map_or(0.0, |e| f64::from(e.amplifier + 1) * 0.2).min(1.0);
    let hurt = |game: &Game<'_>, c: [f64; 3]| {
        let t = ca::raw_damage(dist(c, target_feet), exposure(game, c, tbox.0, tbox.1));
        let own =
            ca::after_armor(ca::raw_damage(dist(c, my_feet), exposure(game, c, mbox.0, mbox.1)), armor, toughness, epf)
                * (1.0 - resisted);
        (t, own)
    };
    // Break: a crystal in reach whose blast passes the limits.
    if wait_break == 0 {
        let crystals: Vec<(u32, [f64; 3])> = game
            .crystals
            .iter()
            .filter(|c| c.id != 0)
            .map(|c| (c.id, [c.position.x, c.position.y, c.position.z]))
            .collect();
        let pick = crystals.into_iter().find(|&(_, c)| {
            if dist(eye, c) > break_range {
                return false;
            }
            let (t, own) = hurt(game, c);
            t >= min_damage && own <= max_self && !(anti_suicide && own >= health)
        });
        if let Some((id, c)) = pick {
            if rotate {
                let (yaw, pitch) = ka::look_at(eye, [c[0], c[1] + 1.0, c[2]]);
                crate::game::remote::mors_crits::set_look(yaw, pitch);
            }
            game.send(S::Attack(play::Attack { id: id as i32 }));
            game.swing_arm();
            game.send(S::Punch(Empty));
            wait_break = break_delay;
        }
    }
    // Place: obsidian or bedrock with air over it, no one in the crystal's room.
    if wait_place == 0 {
        let offhand = game.offhand.as_ref().is_some_and(|s| &*s.item == "minecraft:end_crystal");
        let slot = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == "minecraft:end_crystal"));
        let held = game.held().is_some_and(|s| &*s.item == "minecraft:end_crystal");
        let best = (offhand || held || (auto_switch && slot.is_some()))
            .then(|| {
                let name = |x: i32, y: i32, z: i32| {
                    game.pack
                        .assets
                        .registry
                        .state(game.world.block(x, y, z))
                        .map(|s| s.name.to_string())
                        .unwrap_or_default()
                };
                let air = |x: i32, y: i32, z: i32| game.res.facts().is_air(game.world.block(x, y, z));
                let taken: Vec<([f64; 3], [f64; 3])> = game
                    .mobs
                    .iter()
                    .filter(|m| !m.removed)
                    .map(|m| {
                        let b = m.bounds();
                        let (a, z) = (b.min_position(), b.max_position());
                        ([a.x, a.y, a.z], [z.x, z.y, z.z])
                    })
                    .chain(std::iter::once(mbox))
                    .collect();
                let (tx, ty, tz) =
                    (target_feet[0].floor() as i32, target_feet[1].floor() as i32, target_feet[2].floor() as i32);
                let mut spots = Vec::new();
                for x in tx - 3..=tx + 3 {
                    for z in tz - 3..=tz + 3 {
                        for y in ty - 2..=ty + 1 {
                            let n = name(x, y, z);
                            if n != "minecraft:obsidian" && n != "minecraft:bedrock" {
                                continue;
                            }
                            if !air(x, y + 1, z) {
                                continue;
                            }
                            let top = [f64::from(x) + 0.5, f64::from(y) + 1.0, f64::from(z) + 0.5];
                            if dist(eye, top) > place_range {
                                continue;
                            }
                            let room = (
                                [f64::from(x), f64::from(y) + 1.0, f64::from(z)],
                                [f64::from(x) + 1.0, f64::from(y) + 3.0, f64::from(z) + 1.0],
                            );
                            if taken.iter().any(|(a, b)| (0..3).all(|k| a[k] < room.1[k] && b[k] > room.0[k])) {
                                continue;
                            }
                            let (t, own) = hurt(game, top);
                            spots.push(ca::Spot { block: [x, y, z], target: t, own });
                        }
                    }
                }
                ca::best(&spots, min_damage, max_self, anti_suicide, health)
            })
            .flatten();
        {
            if let Some(best) = best {
                let hand = if offhand && !held { 1 } else { 0 };
                if hand == 0
                    && !held
                    && let Some(s) = slot
                {
                    game.selected = s;
                }
                game.remote_send_carried();
                let p = best.block;
                if rotate {
                    let (yaw, pitch) =
                        ka::look_at(eye, [f64::from(p[0]) + 0.5, f64::from(p[1]) + 1.0, f64::from(p[2]) + 0.5]);
                    crate::game::remote::mors_crits::set_look(yaw, pitch);
                }
                let seq = game.next_sequence();
                game.send(S::UseItemOn(play::UseItemOn {
                    hand,
                    pos: p,
                    face: 1,
                    cursor: [0.5, 1.0, 0.5],
                    inside: false,
                    world_border: false,
                    sequence: seq,
                }));
                game.swing_arm();
                game.send(S::Punch(Empty));
                wait_place = place_delay;
            }
        }
    }
    done(wait_place, wait_break);
}

/// Crystal Aura: the share of the box `lo`..`hi` a blast at `c` sees (27 points through it).
fn exposure(game: &Game<'_>, c: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> f64 {
    let mut seen = 0;
    let mut all = 0;
    for fx in [0.1, 0.5, 0.9] {
        for fy in [0.1, 0.5, 0.9] {
            for fz in [0.1, 0.5, 0.9] {
                all += 1;
                let p = [lo[0] + (hi[0] - lo[0]) * fx, lo[1] + (hi[1] - lo[1]) * fy, lo[2] + (hi[2] - lo[2]) * fz];
                if clear(game, c, p) {
                    seen += 1;
                }
            }
        }
    }
    f64::from(seen) / f64::from(all)
}

/// The nearest enemy within `range` of the feet: (id, feet, box min, box max).
pub(in crate::game) fn enemy(
    game: &Game<'_>,
    range: f64,
    players: bool,
    mobs: bool,
) -> Option<(u32, [f64; 3], [f64; 3], [f64; 3])> {
    let me = game.player.as_ref()?;
    let (my_id, my) = (me.entity_id as i64, [me.position.x, me.position.y, me.position.z]);
    let dist = |a: [f64; 3]| ((a[0] - my[0]).powi(2) + (a[1] - my[1]).powi(2) + (a[2] - my[2]).powi(2)).sqrt();
    game.mobs
        .iter()
        .filter(|m| !m.removed && m.alive() && m.id as i64 != my_id)
        .filter(|m| {
            if m.kind.id == PLAYER {
                players
                    && !crate::game::mors_world::not_target(game, m.id)
                    && !game.remote_player_name(m.id).is_some_and(|n| {
                        let uuid = game.remote_player_uuid(m.id).map(|u| format!("{u:032x}"));
                        runtime::with(|rt| rt.registry.is_friend(n, uuid.as_deref()))
                    })
            } else {
                mobs && m.is_enemy()
            }
        })
        .map(|m| {
            let (a, b) = (m.bounds().min_position(), m.bounds().max_position());
            (m.id, [m.position.x, m.position.y, m.position.z], [a.x, a.y, a.z], [b.x, b.y, b.z])
        })
        .filter(|e| dist(e.1) <= range)
        .min_by(|a, b| dist(a.1).total_cmp(&dist(b.1)))
}

/// The player's own defence against a blast: (armor, toughness, protection EPF, Resistance's share).
fn blast_defence(game: &mut Game<'_>) -> (f64, f64, f64, f64) {
    let (armor, toughness) = game.player.as_mut().map_or((0.0, 0.0), |p| {
        (p.attribute("minecraft:armor").unwrap_or(0.0), p.attribute("minecraft:armor_toughness").unwrap_or(0.0))
    });
    let epf: f64 = game
        .armor
        .iter()
        .flatten()
        .map(|a| {
            f64::from(
                a.enchantment_level("minecraft:blast_protection") * 2 + a.enchantment_level("minecraft:protection"),
            )
        })
        .sum();
    let resisted = game.potions.effects.get("resistance").map_or(0.0, |e| f64::from(e.amplifier + 1) * 0.2).min(1.0);
    (armor, toughness, epf, resisted)
}

/// The share of a box a blast at the centre of block `b` sees, its rays starting at the block's
/// surface (the block itself goes first: an anchor is removed before it explodes).
fn exposure_out_of(game: &Game<'_>, b: [i32; 3], lo: [f64; 3], hi: [f64; 3]) -> f64 {
    let c = [f64::from(b[0]) + 0.5, f64::from(b[1]) + 0.5, f64::from(b[2]) + 0.5];
    let mut seen = 0;
    let mut all = 0;
    for fx in [0.1, 0.5, 0.9] {
        for fy in [0.1, 0.5, 0.9] {
            for fz in [0.1, 0.5, 0.9] {
                all += 1;
                let p = [lo[0] + (hi[0] - lo[0]) * fx, lo[1] + (hi[1] - lo[1]) * fy, lo[2] + (hi[2] - lo[2]) * fz];
                let d = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
                let out = 0.9_f64.min(len);
                let start = [c[0] + d[0] / len * out, c[1] + d[1] / len * out, c[2] + d[2] / len * out];
                if clear(game, start, p) {
                    seen += 1;
                }
            }
        }
    }
    f64::from(seen) / f64::from(all)
}

/// What a blast aura may do: Anchor Aura's and Bed Aura's limits.
struct Blast {
    target_range: f64,
    place_range: f64,
    min_damage: f64,
    max_self: f64,
    anti_suicide: bool,
    players: bool,
    mobs: bool,
}

/// The air cells by the nearest enemy a power-5 blast could go off in within the limits, best
/// first (damage to the target less half one's own), and every mob's box (with the player's).
fn blast_cells(game: &mut Game<'_>, l: &Blast) -> Option<(Vec<([i32; 3], f64)>, Vec<([f64; 3], [f64; 3])>)> {
    use ::mors::core::modules::anchor_aura as aa;
    use ::mors::core::modules::crystal_aura::after_armor;
    let (_, target_feet, tlo, thi) = enemy(game, l.target_range, l.players, l.mobs)?;
    let eye = game.eye_position()?;
    let (my_feet, mlo, mhi, health) = game.player.as_ref().map(|p| {
        let (a, b) = (p.bounds().min_position(), p.bounds().max_position());
        (
            [p.position.x, p.position.y, p.position.z],
            [a.x, a.y, a.z],
            [b.x, b.y, b.z],
            f64::from(p.health.health() + p.health.absorption()),
        )
    })?;
    let (armor, toughness, epf, resisted) = blast_defence(game);
    let dist =
        |a: [f64; 3], b: [f64; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let boxes: Vec<([f64; 3], [f64; 3])> = game
        .mobs
        .iter()
        .filter(|m| !m.removed)
        .map(|m| {
            let (a, b) = (m.bounds().min_position(), m.bounds().max_position());
            ([a.x, a.y, a.z], [b.x, b.y, b.z])
        })
        .chain(std::iter::once((mlo, mhi)))
        .collect();
    let (tx, ty, tz) = (target_feet[0].floor() as i32, target_feet[1].floor() as i32, target_feet[2].floor() as i32);
    let mut cells = Vec::new();
    for x in tx - 2..=tx + 2 {
        for z in tz - 2..=tz + 2 {
            for y in ty..=ty + 1 {
                let p = [x, y, z];
                if !game.res.facts().is_air(game.world.block(x, y, z)) {
                    continue;
                }
                let c = [f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5];
                if dist(eye, c) > l.place_range || overlaps(&boxes, p) {
                    continue;
                }
                let t = aa::raw_damage(dist(c, target_feet), exposure_out_of(game, p, tlo, thi));
                let own = after_armor(
                    aa::raw_damage(dist(c, my_feet), exposure_out_of(game, p, mlo, mhi)),
                    armor,
                    toughness,
                    epf,
                ) * (1.0 - resisted);
                if t < l.min_damage || own > l.max_self || (l.anti_suicide && own >= health) {
                    continue;
                }
                cells.push((p, t - own * 0.5));
            }
        }
    }
    cells.sort_by(|a, b| b.1.total_cmp(&a.1));
    Some((cells, boxes))
}

/// Whether block cell `p` cuts into any of `boxes`.
fn overlaps(boxes: &[([f64; 3], [f64; 3])], p: [i32; 3]) -> bool {
    let lo = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
    boxes.iter().any(|(a, b)| (0..3).all(|k| a[k] < lo[k] + 1.0 && b[k] > lo[k]))
}

/// The held item used on face `face` of block `pos`, with a swing.
fn use_on(game: &mut Game<'_>, pos: [i32; 3], face: i32) {
    game.remote_send_carried();
    let seq = game.next_sequence();
    let d = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]][face as usize];
    let cursor = [0.5 + 0.5 * d[0] as f32, 0.5 + 0.5 * d[1] as f32, 0.5 + 0.5 * d[2] as f32];
    game.send(S::UseItemOn(play::UseItemOn {
        hand: 0,
        pos,
        face,
        cursor,
        inside: false,
        world_border: false,
        sequence: seq,
    }));
    game.swing_arm();
    game.send(S::Punch(Empty));
}

/// Anchor Aura: a respawn anchor placed by the nearest enemy, charged, then set off.
fn anchor(game: &mut Game<'_>) {
    use ::mors::core::modules::anchor_aura::{self as aa, Step};
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(aa::ID) && !r.panicked()).then(|| {
            (
                [
                    r.float(aa::ID, "target_range"),
                    r.float(aa::ID, "place_range"),
                    r.float(aa::ID, "min_damage"),
                    r.float(aa::ID, "max_self"),
                ],
                r.bool(aa::ID, "anti_suicide"),
                r.int(aa::ID, "delay") as u32,
                (r.bool(aa::ID, "players"), r.bool(aa::ID, "mobs")),
                rt.modules.anchor_aura,
            )
        })
    });
    let Some(([target_range, place_range, min_damage, max_self], anti_suicide, delay, (players, mobs), step)) = o
    else {
        runtime::with(|rt| rt.modules.anchor_aura = Step::Idle);
        return;
    };
    let set = |s: Step| runtime::with(|rt| rt.modules.anchor_aura = s);
    if !in_world(game, true) || game.dim.id() == "minecraft:the_nether" {
        return;
    }
    let slot_of = |game: &Game<'_>, item: &str| (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == item));
    let is_anchor = |game: &Game<'_>, p: [i32; 3]| {
        game.pack
            .assets
            .registry
            .state(game.world.block(p[0], p[1], p[2]))
            .is_some_and(|s| &*s.name == "minecraft:respawn_anchor")
    };
    match step {
        Step::Placed(p, n) if n > 0 => set(Step::Placed(p, n - 1)),
        Step::Charged(p, n) if n > 0 => set(Step::Charged(p, n - 1)),
        Step::Cooling(n) => set(if n == 0 { Step::Idle } else { Step::Cooling(n - 1) }),
        Step::Placed(p, _) => {
            let Some(glow) = slot_of(game, "minecraft:glowstone") else {
                set(Step::Idle);
                return;
            };
            if !is_anchor(game, p) {
                set(Step::Idle);
                return;
            }
            game.selected = glow;
            use_on(game, p, 1);
            set(Step::Charged(p, delay));
        }
        Step::Charged(p, _) => {
            if is_anchor(game, p) {
                // Anything but glowstone sets a charged anchor off.
                if let Some(other) =
                    (0..9).find(|&i| game.stack_in(i).is_none_or(|s| &*s.item != "minecraft:glowstone"))
                {
                    game.selected = other;
                    use_on(game, p, 1);
                }
            }
            set(Step::Cooling(delay));
        }
        Step::Idle => {
            let (Some(anchor_slot), Some(_)) =
                (slot_of(game, "minecraft:respawn_anchor"), slot_of(game, "minecraft:glowstone"))
            else {
                return;
            };
            let limits = Blast { target_range, place_range, min_damage, max_self, anti_suicide, players, mobs };
            let Some((cells, _)) = blast_cells(game, &limits) else { return };
            let solid = |game: &Game<'_>, p: [i32; 3]| {
                !game.mob_world_base(&[]).block_collision_boxes(p[0], p[1], p[2]).is_empty()
            };
            let dirs = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
            let best = cells.into_iter().find_map(|(p, _)| {
                (0..6).find_map(|d| {
                    let n = [p[0] + dirs[d][0], p[1] + dirs[d][1], p[2] + dirs[d][2]];
                    solid(game, n).then_some((p, n, (d ^ 1) as i32))
                })
            });
            let Some((p, n, face)) = best else { return };
            game.selected = anchor_slot;
            use_on(game, n, face);
            set(Step::Placed(p, delay));
        }
    }
}

/// Bed Aura: outside the Overworld, a bed laid by the nearest enemy with its head in the best
/// blast cell, then used (the server blows a bed up at its head).
fn bed(game: &mut Game<'_>) {
    use ::mors::core::modules::bed_aura::{self as ba, Step};
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ba::ID) && !r.panicked()).then(|| {
            (
                Blast {
                    target_range: r.float(ba::ID, "target_range"),
                    place_range: r.float(ba::ID, "place_range"),
                    min_damage: r.float(ba::ID, "min_damage"),
                    max_self: r.float(ba::ID, "max_self"),
                    anti_suicide: r.bool(ba::ID, "anti_suicide"),
                    players: r.bool(ba::ID, "players"),
                    mobs: r.bool(ba::ID, "mobs"),
                },
                r.int(ba::ID, "delay") as u32,
                rt.modules.bed_aura,
            )
        })
    });
    let Some((limits, delay, step)) = o else {
        runtime::with(|rt| rt.modules.bed_aura = Step::Idle);
        return;
    };
    let set = |s: Step| runtime::with(|rt| rt.modules.bed_aura = s);
    if !in_world(game, true) || game.dim.id() == "minecraft:overworld" {
        return;
    }
    let is_bed = |game: &Game<'_>, p: [i32; 3]| {
        game.pack.assets.registry.state(game.world.block(p[0], p[1], p[2])).is_some_and(|s| s.name.ends_with("_bed"))
    };
    match step {
        Step::Placed(p, n) if n > 0 => set(Step::Placed(p, n - 1)),
        Step::Cooling(n) => set(if n == 0 { Step::Idle } else { Step::Cooling(n - 1) }),
        Step::Placed(p, _) => {
            // Any part does: the server moves to the head (sneaking would place instead).
            if is_bed(game, p) && !game.keys.held(horizon_client::actions::Action::Sneak) {
                use_on(game, p, 1);
            }
            set(Step::Cooling(delay));
        }
        Step::Idle => {
            let Some(slot) = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| s.item.ends_with("_bed"))) else {
                return;
            };
            let Some((cells, boxes)) = blast_cells(game, &limits) else { return };
            let Some(eye) = game.eye_position() else { return };
            let solid = |game: &Game<'_>, p: [i32; 3]| {
                !game.mob_world_base(&[]).block_collision_boxes(p[0], p[1], p[2]).is_empty()
            };
            let air = |game: &Game<'_>, p: [i32; 3]| game.res.facts().is_air(game.world.block(p[0], p[1], p[2]));
            let near = |p: [i32; 3]| nk_distance(eye, p) <= limits.place_range;
            // The head in the blast cell, the foot behind it on solid ground.
            let best = cells.into_iter().find_map(|(head, _)| {
                ba::FACINGS.iter().find_map(|&d| {
                    let foot = [head[0] - d[0], head[1], head[2] - d[1]];
                    let under = [foot[0], foot[1] - 1, foot[2]];
                    (air(game, foot) && !overlaps(&boxes, foot) && solid(game, under) && near(foot))
                        .then_some((foot, under, d))
                })
            });
            let Some((foot, under, d)) = best else { return };
            let yaw = ba::yaw_of(d);
            crate::game::remote::mors_crits::set_look(yaw, game.pitch);
            let on_ground = game.player.as_ref().is_some_and(|p| p.ground.on_ground);
            game.send(S::MovePlayerRot(play::MovePlayerRot { yaw, pitch: game.pitch, flags: u8::from(on_ground) }));
            game.selected = slot;
            use_on(game, under, 1);
            set(Step::Placed(foot, delay));
        }
    }
}

/// From the eye to the centre of block `p`.
fn nk_distance(eye: [f64; 3], p: [i32; 3]) -> f64 {
    ::mors::core::modules::nuker::distance(eye, p)
}
