// Aiming and small player helpers, the game side: Aim Assist, Bow Aimbot, Anti Blind, EXP
// Thrower, Auto Disable, Enderman Look, Click TP. Added as `game::remote::mors_aim`, inside the
// server client's module.
use crate::game::Game;
use ::mors::core::modules::{
    aim_assist as aa, anti_blind, auto_disable as ad, bow_aimbot as ba, click_tp, enderman_look, exp_thrower as xt,
};
use ::mors::core::runtime;
use horizon_protocol::packets::play::{self, Clientbound as C, Serverbound as S};

const PLAYER: &str = "minecraft:player";

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    anti_blind(game);
    auto_disable(game);
    recast(game);
    extinguish(game);
    clutch(game);
    wind_charge(game);
    if game.player.is_none() || !game.playing() {
        return;
    }
    aim(game);
    bow(game);
    shoot(game);
    enderman(game);
    exp(game);
    click(game);
    ghost_hand(game);
}

/// Ghost Hand: a use press that meets no container opens the first one along the view within
/// reach, through the blocks in front.
fn ghost_hand(game: &mut Game<'_>) {
    use ::mors::core::modules::ghost_hand as gh;
    let on = runtime::with(|rt| rt.registry.is_on(gh::ID));
    let down = game.right || game.agent_mouse_holds[1] || game.input_holds("key.use");
    let pressed = runtime::with(|rt| !std::mem::replace(&mut rt.modules.ghost_down, down)) && down;
    if !on || !pressed || game.station.is_some() || game.container.is_some() {
        return;
    }
    let name = |game: &Game<'_>, p: [i32; 3]| {
        game.pack
            .assets
            .registry
            .state(game.world.block(p[0], p[1], p[2]))
            .map(|s| s.name.to_string())
            .unwrap_or_default()
    };
    if game.pick().is_some_and(|h| gh::container(&name(game, h.pos))) {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let look = horizon_client::gizmos::view_vector(game.pitch, game.yaw);
    let reach = game.block_interaction_range();
    let mut last = [i32::MIN; 3];
    let mut found = None;
    let mut t = 0.0;
    while t <= reach {
        let p = [
            (eye[0] + look[0] * t).floor() as i32,
            (eye[1] + look[1] * t).floor() as i32,
            (eye[2] + look[2] * t).floor() as i32,
        ];
        if p != last {
            last = p;
            if gh::container(&name(game, p)) {
                found = Some(p);
                break;
            }
        }
        t += 0.05;
    }
    let Some(pos) = found else { return };
    // The face toward the eye, on the larger axis of the way back.
    let back =
        [eye[0] - (f64::from(pos[0]) + 0.5), eye[1] - (f64::from(pos[1]) + 0.5), eye[2] - (f64::from(pos[2]) + 0.5)];
    let axis = (0..3).max_by(|&a, &b| back[a].abs().total_cmp(&back[b].abs())).unwrap_or(1);
    let face = match (axis, back[axis] >= 0.0) {
        (0, false) => 4,
        (0, true) => 5,
        (1, false) => 0,
        (1, true) => 1,
        (_, false) => 2,
        _ => 3,
    };
    let seq = game.next_sequence();
    game.send(S::UseItemOn(play::UseItemOn {
        hand: 0,
        pos,
        face,
        cursor: [0.5, 0.5, 0.5],
        inside: false,
        world_border: false,
        sequence: seq,
    }));
    game.swing_arm();
}

/// The server moved the player (a setback, or a teleport).
pub(in crate::game) fn packet(_game: &mut Game<'_>, packet: &play::Clientbound) {
    if matches!(packet, C::PlayerPosition(_))
        && runtime::with(|rt| rt.registry.is_on(ad::ID) && rt.registry.bool(ad::ID, "setback"))
    {
        disable_listed("Set back");
    }
}

fn disable_listed(why: &str) {
    runtime::with(|rt| {
        let list = rt.registry.list(ad::ID, "modules").to_vec();
        let mut off = Vec::new();
        for id in list {
            if let Some(i) = rt.registry.index(id.trim())
                && rt.registry.state(i).on
            {
                rt.registry.set_on(i, false);
                off.push(::mors::core::lang::tr(rt.registry.info(i).name));
            }
        }
        if !off.is_empty() {
            rt.registry.notify(
                ::mors::core::registry::NoticeKind::Info,
                ::mors::core::lang::trf(
                    "{why}: {list} off",
                    &[("why", &::mors::core::lang::tr(why)), ("list", &off.join(", "))],
                ),
            );
        }
    });
}

fn auto_disable(game: &mut Game<'_>) {
    let alive = game.player.is_some() && !matches!(game.screen, crate::game::Screen::Dead);
    let (on, death, was) = runtime::with(|rt| {
        let was = std::mem::replace(&mut rt.modules.was_alive, alive);
        (rt.registry.is_on(ad::ID), rt.registry.bool(ad::ID, "death"), was)
    });
    if on && death && was && !alive {
        disable_listed("Died");
    }
}

fn anti_blind(game: &mut Game<'_>) {
    let hidden: Vec<&'static str> = runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(anti_blind::ID) || r.panicked() {
            return Vec::new();
        }
        anti_blind::EFFECTS.iter().copied().filter(|e| r.has(anti_blind::ID, "effects", e)).collect()
    });
    if !hidden.is_empty() {
        game.potions.effects.list.retain(|e| !hidden.contains(&e.id));
    }
    status_effects(game);
}

/// No Status Effects: the chosen effects off this client.
fn status_effects(game: &mut Game<'_>) {
    use ::mors::core::modules::no_status_effects as ns;
    let hidden: Vec<&'static str> = runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(ns::ID) || r.panicked() {
            return Vec::new();
        }
        ns::EFFECTS.iter().copied().filter(|e| r.has(ns::ID, "effects", e)).collect()
    });
    if !hidden.is_empty() {
        game.potions.effects.list.retain(|e| !hidden.contains(&e.id));
        // The effects that act through an attribute modifier the server sent keep acting
        // without it: those modifiers go too (the server sends them again when the effect
        // changes).
        if let Some(p) = game.player.as_mut() {
            for id in &hidden {
                if let Some(attribute) = ns::attribute(id) {
                    let _ = p.set_modifier(attribute, &format!("minecraft:effect.{id}"), 0.0, "add_value", false);
                }
            }
        }
    }
    potion_spoof(game);
}

thread_local! {
    /// Potion Spoof: the effects it gave (taken back when it turns off or the choice changes).
    static SPOOFED: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Potion Spoof: the chosen effects kept on this client, endless.
fn potion_spoof(game: &mut Game<'_>) {
    use ::mors::core::modules::potion_spoof as ps;
    use horizon_client_render::effects::EffectInstance;
    let (wanted, level): (Vec<&'static str>, i32) = runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(ps::ID) || r.panicked() {
            return (Vec::new(), 0);
        }
        (
            ps::EFFECTS.iter().copied().filter(|e| r.has(ps::ID, "effects", e)).collect(),
            r.int(ps::ID, "level") as i32 - 1,
        )
    });
    let list = &mut game.potions.effects.list;
    SPOOFED.with_borrow_mut(|given| {
        // Ours are endless; one the server sent since (with a duration) stays.
        given.retain(|id| {
            let keep = wanted.contains(id);
            if !keep {
                list.retain(|e| !(e.id == *id && e.duration == -1 && !e.visible));
            }
            keep
        });
        for id in &wanted {
            match list.iter_mut().find(|e| e.id == *id) {
                Some(e) if e.duration == -1 && !e.visible => e.amplifier = level,
                Some(_) => {}
                None => {
                    let mut e = EffectInstance::new(id, -1, level);
                    e.visible = false;
                    list.push(e);
                    if !given.contains(id) {
                        given.push(id);
                    }
                }
            }
        }
    });
}

/// A target the aiming modules may take: its box, its velocity, how far from the eye.
struct Target {
    min: [f64; 3],
    max: [f64; 3],
    velocity: [f64; 3],
    distance: f64,
}

fn targets(game: &Game<'_>, kinds: &[&str], range: f64, fov: f32, walls: bool) -> Vec<Target> {
    let Some(eye) = game.eye_position() else { return Vec::new() };
    let me = game.player.as_ref().map(|p| p.entity_id as i64);
    let mut out = Vec::new();
    for m in &game.mobs {
        if m.removed || !m.alive() || Some(m.id as i64) == me || Some(m.id) == game.riding {
            continue;
        }
        let kind = if m.kind.id == PLAYER {
            "players"
        } else if m.is_enemy() {
            "hostile"
        } else {
            "passive"
        };
        if !kinds.contains(&kind) {
            continue;
        }
        if kind == "players" {
            if crate::game::mors_world::not_target(game, m.id) {
                continue;
            }
            let name = game.remote_player_name(m.id).map(str::to_owned);
            let uuid = game.remote_player_uuid(m.id).map(|u| format!("{u:032x}"));
            if name.is_some_and(|n| runtime::with(|rt| rt.registry.is_friend(&n, uuid.as_deref()))) {
                continue;
            }
        }
        let (lo, hi) = (m.bounds().min_position(), m.bounds().max_position());
        let (min, max) = ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]);
        let c = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, (min[2] + max[2]) / 2.0];
        let distance = ((c[0] - eye[0]).powi(2) + (c[1] - eye[1]).powi(2) + (c[2] - eye[2]).powi(2)).sqrt();
        if distance > range {
            continue;
        }
        let (yaw, _) = aa::angles(eye, c);
        if aa::wrap(yaw - game.yaw).abs() > fov / 2.0 {
            continue;
        }
        if !walls {
            let d = [c[0] - eye[0], c[1] - eye[1], c[2] - eye[2]];
            let dir = [d[0] / distance, d[1] / distance, d[2] / distance];
            if game.clip_ray(eye, dir, distance).is_some() {
                continue;
            }
        }
        out.push(Target { min, max, velocity: [m.velocity.x, m.velocity.y, m.velocity.z], distance });
    }
    out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    out
}

fn aim(game: &mut Game<'_>) {
    let (on, kinds, range, fov, speed, part, walls, only_attack) = runtime::with(|rt| {
        let r = &rt.registry;
        let kinds: Vec<&'static str> = aa::TARGETS.iter().copied().filter(|k| r.has(aa::ID, "targets", k)).collect();
        (
            r.is_on(aa::ID),
            kinds,
            r.float(aa::ID, "range"),
            r.int(aa::ID, "fov") as f32,
            r.float(aa::ID, "speed") as f32,
            r.choice(aa::ID, "part"),
            r.bool(aa::ID, "walls"),
            r.bool(aa::ID, "only_attack"),
        )
    });
    if !on || (only_attack && !crate::game::mors_bus::attack_held(game)) {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let Some(t) = targets(game, &kinds, range, fov, walls).into_iter().next() else { return };
    let to = [(t.min[0] + t.max[0]) / 2.0, aa::part_y(part, t.min[1], t.max[1]), (t.min[2] + t.max[2]) / 2.0];
    let (ty, tp) = aa::angles(eye, to);
    (game.yaw, game.pitch) = aa::step(game.yaw, game.pitch, ty, tp, speed);
}

fn bow(game: &mut Game<'_>) {
    let (on, kinds, range, fov, predict) = runtime::with(|rt| {
        let r = &rt.registry;
        let kinds: Vec<&'static str> = aa::TARGETS.iter().copied().filter(|k| r.has(ba::ID, "targets", k)).collect();
        (r.is_on(ba::ID), kinds, r.float(ba::ID, "range"), r.int(ba::ID, "fov") as f32, r.bool(ba::ID, "predict"))
    });
    let Some((slot, ticks)) = game.using else { return };
    if !on || !game.stack_in(slot).is_some_and(|s| matches!(&*s.item, "minecraft:bow" | "minecraft:crossbow")) {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let Some(t) = targets(game, &kinds, range, fov, false).into_iter().next() else { return };
    let v = ba::speed(ticks.max(20));
    let mut to = [(t.min[0] + t.max[0]) / 2.0, (t.min[1] + t.max[1]) / 2.0, (t.min[2] + t.max[2]) / 2.0];
    if predict {
        // The flight takes about distance / speed ticks; the target goes on meanwhile.
        let flight = t.distance / v;
        to = [to[0] + t.velocity[0] * flight, to[1], to[2] + t.velocity[2] * flight];
    }
    let (yaw, _) = aa::angles(eye, to);
    let x = ((to[0] - eye[0]).powi(2) + (to[2] - eye[2]).powi(2)).sqrt();
    if let Some(pitch) = ba::pitch(x, to[1] - eye[1], v) {
        game.yaw = yaw;
        game.pitch = pitch;
    }
}

/// Auto Shoot: the first listed throwable in the hotbar thrown at the nearest target, its look in
/// the UseItem packet.
fn shoot(game: &mut Game<'_>) {
    use ::mors::core::modules::auto_shoot as sh;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        rt.modules.shoot_wait = rt.modules.shoot_wait.saturating_sub(1);
        let fighting = r.is_on(::mors::core::modules::kill_aura::ID) && rt.modules.kill_aura.striker.last.is_some();
        (r.is_on(sh::ID)
            && !r.panicked()
            && rt.modules.shoot_wait == 0
            && !(fighting && r.bool(sh::ID, "not_fighting")))
        .then(|| {
            let kinds: Vec<&'static str> =
                aa::TARGETS.iter().copied().filter(|k| r.has(sh::ID, "targets", k)).collect();
            let items: Vec<&'static str> = sh::ITEMS.iter().copied().filter(|k| r.has(sh::ID, "items", k)).collect();
            (kinds, items, r.float(sh::ID, "range"), r.int(sh::ID, "fov") as f32, r.int(sh::ID, "delay") as u32)
        })
    });
    let Some((kinds, items, range, fov, delay)) = o else { return };
    if game.using.is_some() || !combat_ready(game) {
        return;
    }
    let Some((slot, item)) = (0..9).find_map(|i| {
        game.stack_in(i).and_then(|s| {
            let short = s.item.trim_start_matches("minecraft:");
            items.contains(&short).then(|| (i, s.item.to_string()))
        })
    }) else {
        return;
    };
    let Some(eye) = game.eye_position() else { return };
    let Some(t) = targets(game, &kinds, range, fov, false).into_iter().next() else { return };
    let (v, g) = sh::ballistics(&item);
    let flight = t.distance / v;
    let c = [(t.min[0] + t.max[0]) / 2.0, (t.min[1] + t.max[1]) / 2.0, (t.min[2] + t.max[2]) / 2.0];
    let to = [c[0] + t.velocity[0] * flight, c[1], c[2] + t.velocity[2] * flight];
    let (yaw, _) = aa::angles(eye, to);
    let x = ((to[0] - eye[0]).powi(2) + (to[2] - eye[2]).powi(2)).sqrt();
    let Some(pitch) = ba::pitch_with(x, to[1] - eye[1], v, g) else { return };
    let before = game.selected;
    game.selected = slot;
    game.remote_send_carried();
    let seq = game.next_sequence();
    game.send(S::UseItem(play::UseItem { hand: 0, sequence: seq, yaw, pitch }));
    game.swing_arm();
    game.selected = before;
    game.remote_send_carried();
    runtime::with(|rt| rt.modules.shoot_wait = delay);
}

/// No screen open, alive, in a world.
fn combat_ready(game: &Game<'_>) -> bool {
    game.player.is_some() && game.remote.is_some() && game.playing() && !game.spectator()
}

fn enderman(game: &mut Game<'_>) {
    if !runtime::with(|rt| rt.registry.is_on(enderman_look::ID)) {
        return;
    }
    if stared_enderman(game) {
        game.pitch = (game.pitch + 35.0).min(90.0);
    }
}

/// `Enderman.isBeingStaredBy` from this side: an enderman within 64 blocks whose eyes lie in the
/// cone of 0.025 / distance around the view, in sight (the crosshair's reach doesn't matter).
fn stared_enderman(game: &Game<'_>) -> bool {
    let Some(Some(eye)) = game.player.as_ref().map(|_| game.eye_position()) else { return false };
    // A carved pumpkin on the head: endermen don't mind.
    if game.armor[0].as_ref().is_some_and(|h| &*h.item == "minecraft:carved_pumpkin") {
        return false;
    }
    let (yaw, pitch) = (f64::from(game.yaw).to_radians(), f64::from(game.pitch).to_radians());
    let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    game.mobs.iter().filter(|m| &*m.kind.id == "minecraft:enderman").any(|m| {
        let to = [m.position.x, m.eye_y(), m.position.z];
        let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
        let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if !(1.0e-6..=64.0).contains(&dist) {
            return false;
        }
        let dot = (look[0] * d[0] + look[1] * d[1] + look[2] * d[2]) / dist;
        dot > 1.0 - 0.025 / dist && game.clip_ray(eye, [d[0] / dist, d[1] / dist, d[2] / dist], dist).is_none()
    })
}

fn exp(game: &mut Game<'_>) {
    let (on, only_repair, threshold, delay, turn_off, wait) = runtime::with(|rt| {
        let r = &rt.registry;
        let w = &mut rt.modules.exp_wait;
        *w = w.saturating_sub(1);
        (
            r.is_on(xt::ID),
            r.bool(xt::ID, "only_repair"),
            r.int(xt::ID, "threshold") as f32 / 100.0,
            r.int(xt::ID, "delay") as u32,
            r.bool(xt::ID, "turn_off"),
            *w,
        )
    });
    if !on || wait > 0 || game.using.is_some() {
        return;
    }
    let items = game.items();
    let worn = |s: &horizon_client::items::ItemStack| {
        let max = horizon_items::durability::stack_max_damage(items, s);
        s.enchantment_level("minecraft:mending") > 0
            && max > 0
            && (max.saturating_sub(s.damage) as f32) < max as f32 * threshold
    };
    let needs = game.armor.iter().flatten().any(worn)
        || game.offhand.as_ref().is_some_and(worn)
        || game.held().is_some_and(worn);
    if only_repair && !needs {
        if turn_off {
            runtime::with(|rt| {
                if let Some(i) = rt.registry.index(xt::ID) {
                    rt.registry.set_on(i, false);
                }
            });
        }
        return;
    }
    let Some(slot) = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == "minecraft:experience_bottle"))
    else {
        return;
    };
    let before = game.selected;
    game.selected = slot;
    game.remote_send_carried();
    let seq = game.next_sequence();
    // Straight down: the rotation rides in the packet, the view stays.
    game.send(S::UseItem(play::UseItem { hand: 0, sequence: seq, yaw: game.yaw, pitch: 90.0 }));
    game.selected = before;
    game.remote_send_carried();
    runtime::with(|rt| rt.modules.exp_wait = delay);
}

fn click(game: &mut Game<'_>) {
    let (on, distance) =
        runtime::with(|rt| (rt.registry.is_on(click_tp::ID), rt.registry.float(click_tp::ID, "distance")));
    let down = game.right;
    let pressed = runtime::with(|rt| !std::mem::replace(&mut rt.modules.click_tp_down, down)) && down;
    if !on || !pressed || game.held().is_some() {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let look = horizon_client::gizmos::view_vector(game.pitch, game.yaw);
    let Some(hit) = game.clip_ray(eye, look, distance) else { return };
    let p = hit.pos;
    let clear = |y: i32| {
        let s = game.world.block(p[0], y, p[2]);
        game.res.facts().is_air(s) || game.res.facts().get(s).replaceable
    };
    if !(clear(p[1] + 1) && clear(p[1] + 2)) {
        return;
    }
    if let Some(pl) = game.player.as_mut() {
        pl.position.x = f64::from(p[0]) + 0.5;
        pl.position.y = f64::from(p[1]) + 1.0;
        pl.position.z = f64::from(p[2]) + 0.5;
        pl.velocity.x = 0.0;
        pl.velocity.y = 0.0;
        pl.velocity.z = 0.0;
    }
}

thread_local! {
    /// Elytra Recast: ticks to the next try.
    static RECAST_WAIT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Elytra Recast: airborne with an elytra and not gliding, the glide starts again (as a jump
/// press would start it: the flag here, START_FALL_FLYING to the server).
fn recast(game: &mut Game<'_>) {
    use ::mors::core::modules::elytra_recast as er;
    let (on, jump, delay) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(er::ID) && !r.panicked(), r.bool(er::ID, "jump"), r.int(er::ID, "delay") as u32)
    });
    let wait = RECAST_WAIT.get();
    if wait > 0 {
        RECAST_WAIT.set(wait - 1);
    }
    if !on
        || wait > 0
        || game.remote.is_none()
        || (jump && !(game.playing() && game.keys.held(horizon_client::actions::Action::Jump)))
    {
        return;
    }
    let levitating = game.potions.effects.get("levitation").is_some();
    let Some(p) = game.player.as_mut() else { return };
    let can = p.glider
        && !p.ground.on_ground
        && !p.flying
        && !p.fall_flying
        && !p.fluids.was_touching_water
        && !levitating
        && p.velocity.y < -0.1;
    if !can {
        return;
    }
    p.fall_flying = true;
    let id = game.remote.as_ref().map_or(0, |r| r.entity_id);
    game.send(S::PlayerCommand(play::PlayerCommand { id, action: 6, data: 0 }));
    RECAST_WAIT.set(delay);
}

/// Extinguish: burning, water poured at the feet from a hotbar bucket, then taken back.
fn extinguish(game: &mut Game<'_>) {
    use ::mors::core::modules::extinguish::{self as ex, Step};
    let (on, cooldown, calm, pick_up, fighting, step) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(ex::ID) && !r.panicked(),
            (r.float(ex::ID, "cooldown") * 20.0) as u32,
            r.bool(ex::ID, "not_in_combat"),
            r.bool(ex::ID, "pick_up"),
            rt.modules.kill_aura.fight.on(),
            rt.modules.extinguish,
        )
    });
    let set = |s: Step| runtime::with(|rt| rt.modules.extinguish = s);
    if !on {
        if step != Step::Idle {
            set(Step::Idle);
        }
        return;
    }
    let use_down = |game: &mut Game<'_>, item: &str| -> bool {
        let Some(slot) = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == item)) else { return false };
        let before = game.selected;
        game.selected = slot;
        game.remote_send_carried();
        let seq = game.next_sequence();
        // Straight down: the rotation rides in the packet, the view stays.
        game.send(S::UseItem(play::UseItem { hand: 0, sequence: seq, yaw: game.yaw, pitch: 90.0 }));
        game.selected = before;
        game.remote_send_carried();
        true
    };
    match step {
        Step::Poured(0) => {
            if pick_up {
                use_down(game, "minecraft:bucket");
            }
            set(Step::Cooling(cooldown));
        }
        Step::Poured(n) => set(Step::Poured(n - 1)),
        Step::Cooling(n) => set(if n == 0 { Step::Idle } else { Step::Cooling(n - 1) }),
        Step::Idle => {
            let Some(p) = game.player.as_ref() else { return };
            let burning = p.fire_ticks > 0 && !p.fluids.was_touching_water && p.ground.on_ground;
            if !burning || game.creative || (calm && fighting) || game.potions.effects.get("fire_resistance").is_some()
            {
                return;
            }
            if use_down(game, "minecraft:water_bucket") {
                set(Step::Poured(4));
            }
        }
    }
}

/// Clutch: a long fall, water poured straight down from a hotbar bucket just above the ground,
/// then taken back once landed.
/// The columns a fall may end on around the player: for each cell within two of its own, the highest
/// block top below the feet (up to six down) with what the bucket does to it.
fn clutch_columns(game: &Game<'_>, x: f64, z: f64, feet: f64) -> Vec<(::mors::core::modules::clutch::Column, bool)> {
    use ::mors::core::modules::clutch as cl;
    let world = game.mob_world_base(&[]);
    let (cx, cz) = (x.floor() as i32, z.floor() as i32);
    let mut out = Vec::new();
    for dz in -2..=2 {
        for dx in -2..=2 {
            let (bx, bz) = (cx + dx, cz + dz);
            // Whether the player's body (0.6 wide) is over this cell.
            let over = (x - 0.3) < f64::from(bx + 1)
                && (x + 0.3) > f64::from(bx)
                && (z - 0.3) < f64::from(bz + 1)
                && (z + 0.3) > f64::from(bz);
            let top_cell = (feet + 0.5).floor() as i32;
            for by in (top_cell - 24..=top_cell).rev() {
                let boxes = world.block_collision_boxes(bx, by, bz);
                let Some(top) = boxes.iter().map(|b| b.max_position().y).reduce(f64::max) else { continue };
                if top > feet + 0.6 {
                    continue;
                }
                let id = game
                    .pack
                    .assets
                    .registry
                    .state(game.world.block(bx, by, bz))
                    .map(|s| s.name.to_string())
                    .unwrap_or_default();
                let free = |y: i32| world.block_collision_boxes(bx, y, bz).is_empty();
                out.push((
                    cl::Column {
                        cell: [bx, by, bz],
                        top,
                        waterlogs: cl::waterloggable(&id),
                        clear: free(by + 1) && free(by + 2),
                    },
                    over,
                ));
                break;
            }
        }
    }
    out
}

/// A bucket used with the look aimed at `to` (the server casts its ray from the packet's angles): the slot it was in.
fn clutch_use(game: &mut Game<'_>, item: &str, to: [f64; 3]) -> Option<usize> {
    let slot = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == item))?;
    clutch_use_slot(game, slot, to).map(|_| slot)
}

/// The item in hotbar `slot` used aimed at `to`: the use's sequence, which the server's `BlockChangedAck` answers.
fn clutch_use_slot(game: &mut Game<'_>, slot: usize, to: [f64; 3]) -> Option<i32> {
    use ::mors::core::modules::aim_assist as aa;
    let eye = game.eye_position()?;
    let (yaw, pitch) = aa::angles(eye, to);
    let before = game.selected;
    game.selected = slot;
    game.remote_send_carried();
    let seq = game.next_sequence();
    game.send(S::UseItem(play::UseItem { hand: 0, sequence: seq, yaw, pitch }));
    game.selected = before;
    game.remote_send_carried();
    Some(seq)
}

fn clutch(game: &mut Game<'_>) {
    use ::mors::core::modules::{clutch as cl, extinguish::Step};
    let (on, min_fall, pick_up, step, poured) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(cl::ID) && !r.panicked(),
            r.float(cl::ID, "min_fall"),
            r.bool(cl::ID, "pick_up"),
            rt.modules.clutch,
            rt.modules.clutch_at,
        )
    });
    let set = |s: Step| runtime::with(|rt| rt.modules.clutch = s);
    runtime::with(|rt| rt.modules.clutch_move = None);
    if !on || game.creative || game.spectator() {
        if step != Step::Idle {
            set(Step::Idle);
        }
        return;
    }
    // The way to steer is the movement keys' own push (the air's acceleration), the one a server can see the input for.
    let push = |vx: f64, vz: f64, want: [f64; 2]| {
        let (dx, dz) = (want[0] - vx, want[1] - vz);
        let len = (dx * dx + dz * dz).sqrt();
        let share = if len > 0.004 { 1.0 } else { 0.0 };
        if len > 1e-6 {
            runtime::with(|rt| rt.modules.clutch_move = Some([dx / len * share, dz / len * share]));
        }
    };
    let has = |game: &Game<'_>, item: &str| (0..9).any(|i| game.stack_in(i).is_some_and(|s| &*s.item == item));
    match step {
        Step::Poured(_) => {
            let Some(p) = game.player.as_ref() else { return };
            // In the water counts as down too: a one-deep pool floats the player on its top.
            let (pos, vy, landed) = (
                [p.position.x, p.position.y, p.position.z],
                p.velocity.y,
                p.ground.on_ground || p.fluids.was_touching_water,
            );
            let Some(cell) = poured else {
                set(Step::Cooling(10));
                return;
            };
            let centre = [f64::from(cell[0]) + 0.5, f64::from(cell[1]) + 0.5, f64::from(cell[2]) + 0.5];
            if !landed {
                // Still falling: stay over the water's cell, whatever the drift.
                let v = cl::steer(
                    [pos[0], pos[2]],
                    [centre[0], centre[2]],
                    ((pos[1] - f64::from(cell[1])) / (-vy).max(0.1)).max(1.0),
                    0.6,
                );
                if let Some(p) = game.player.as_ref() {
                    push(p.velocity.x, p.velocity.z, v);
                }
            }
            if !pick_up {
                if landed {
                    runtime::with(|rt| rt.modules.clutch_at = None);
                    set(Step::Cooling(10));
                }
                return;
            }
            // The water's cell: a source block, or a block holding water in itself.
            let water = game.pack.assets.registry.state(game.world.block(cell[0], cell[1], cell[2])).is_some_and(|s| {
                (&*s.name == "minecraft:water" && s.properties.get("level").is_some_and(|l| l == "0"))
                    || s.properties.get("waterlogged").is_some_and(|w| w == "true")
            });
            // Aimed near the water's top, so a ray from the side comes down onto it.
            let aim = [centre[0], f64::from(cell[1]) + 0.8, centre[2]];
            let reach = game.eye_position().is_some_and(|e| {
                ((e[0] - aim[0]).powi(2) + (e[1] - aim[1]).powi(2) + (e[2] - aim[2]).powi(2)).sqrt() <= 4.2
            });
            let (mut pickup, from, acked) =
                runtime::with(|rt| (rt.modules.clutch_pickup, rt.modules.clutch_slot, rt.modules.block_ack));
            let now =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            match pickup.tick(water, landed, acked, reach, now) {
                cl::Next::Done => {
                    runtime::with(|rt| rt.modules.clutch_at = None);
                    set(Step::Cooling(10));
                    return;
                }
                cl::Next::Take => {
                    // The slot poured from: its empty bucket, even while the client still shows it full (the server's slot
                    // update can come after the water); else any empty bucket on the hotbar.
                    let item = |i: usize| game.stack_in(i).map(|s| s.item.to_string());
                    let slot = match item(from).as_deref() {
                        Some("minecraft:bucket") => Some(from),
                        Some("minecraft:water_bucket") if !pickup.tried => Some(from),
                        _ => (0..9).find(|&i| item(i).as_deref() == Some("minecraft:bucket")),
                    };
                    if let Some(slot) = slot
                        && let Some(seq) = clutch_use_slot(game, slot, aim)
                    {
                        pickup.sent(seq);
                    }
                }
                cl::Next::Wait => {}
            }
            runtime::with(|rt| rt.modules.clutch_pickup = pickup);
            set(Step::Poured(0));
        }
        Step::Cooling(n) => set(if n == 0 { Step::Idle } else { Step::Cooling(n - 1) }),
        Step::Idle => {
            let Some(p) = game.player.as_ref() else { return };
            if p.ground.on_ground
                || p.velocity.y >= 0.0
                || p.fall_distance < min_fall
                || p.fluids.was_touching_water
                || p.fall_flying
            {
                return;
            }
            if !has(game, "minecraft:water_bucket") {
                return;
            }
            let (x, z, feet, vy) = (p.position.x, p.position.z, p.position.y, p.velocity.y);
            let columns = clutch_columns(game, x, z, feet);
            // Where the body lands: the highest top under it.
            let Some(landing) = columns
                .iter()
                .filter(|(_, over)| *over)
                .map(|(c, _)| *c)
                .reduce(|a, b| if b.top > a.top { b } else { a })
            else {
                return;
            };
            let all: Vec<cl::Column> = columns.iter().map(|(c, _)| *c).collect();
            let to_landing = ((feet - landing.top) / (-vy).max(0.1) - 1.0).max(1.0);
            let target = cl::choose(landing, &all, [x, z], cl::shift_in(to_landing));
            let below = feet - landing.top;
            if below < -0.01 || below > 24.0 {
                return;
            }
            let aim = [target.centre()[0], target.top, target.centre()[1]];
            let pour = cl::pour_now(below);
            if pour {
                if let Some(slot) = clutch_use(game, "minecraft:water_bucket", aim) {
                    runtime::with(|rt| {
                        rt.modules.clutch_at = Some(if target.waterlogs {
                            target.cell
                        } else {
                            [target.cell[0], target.cell[1] + 1, target.cell[2]]
                        });
                        rt.modules.clutch_slot = slot;
                        rt.modules.clutch_pickup = cl::Pickup::default();
                    });
                    set(Step::Poured(0));
                }
            } else {
                // On the way to the pour: into the column the water goes in, and held one tick if the next move would pass the reach.
                let ticks = to_landing;
                let v = cl::steer([x, z], target.centre(), ticks, 0.6);
                if let Some(p) = game.player.as_mut() {
                    push(p.velocity.x, p.velocity.z, v);
                    if let Some(vy) = cl::hold_for_pour(below, vy) {
                        p.velocity.y = vy;
                    }
                }
            }
        }
    }
}

/// Auto Wind Charge: the tick a jump leaves the ground, a hotbar wind charge thrown straight down.
fn wind_charge(game: &mut Game<'_>) {
    use ::mors::core::modules::auto_wind_charge as wc;
    let (on, not_sneaking, was) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(wc::ID) && !r.panicked(), r.bool(wc::ID, "sneak"), rt.modules.was_grounded)
    });
    let Some(p) = game.player.as_ref() else { return };
    let grounded = p.ground.on_ground;
    runtime::with(|rt| rt.modules.was_grounded = grounded);
    let jumped = was && !grounded && p.velocity.y > 0.2;
    if !on || !jumped || !game.playing() || (not_sneaking && game.keys.held(horizon_client::actions::Action::Sneak)) {
        return;
    }
    let Some(slot) = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == "minecraft:wind_charge")) else {
        return;
    };
    // An item still cooling down would throw nothing.
    let cooling = game.stack_in(slot).cloned().is_some_and(|st| {
        let info = game.items().get(&st.item).cloned();
        let group = horizon_client::cooldowns::group(&st, info.as_ref().and_then(|i| i.use_cooldown.as_ref()));
        game.cooldowns.is_on_cooldown(&group)
    });
    if cooling {
        return;
    }
    let before = game.selected;
    game.selected = slot;
    game.remote_send_carried();
    let seq = game.next_sequence();
    game.send(S::UseItem(play::UseItem { hand: 0, sequence: seq, yaw: game.yaw, pitch: 90.0 }));
    game.selected = before;
    game.remote_send_carried();
}
