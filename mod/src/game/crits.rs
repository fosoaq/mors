// Criticals and the look the server is told (Derp), the game side. Added as `game::remote::mors_crits`.
//
// Every play packet passes `rewrite` (MODIFY_ARG on `session.send` in `send_play_body`) on its way
// out, after the `net_send` hook let it go: the moves get Criticals' hop and the look Derp (or any
// module calling `set_look`) asks for, while the game's own camera, position and rotation stay.
use crate::game::Game;
use ::mors::core::modules::{blink, criticals as cr, derp, kill_aura};
use ::mors::core::runtime;
use horizon_protocol::packets::play::{self, Serverbound as S};
use std::cell::{Cell, RefCell};

#[derive(Default)]
struct Crit {
    hop: cr::Hop,
    /// The blow held back (its Attack, then its swing).
    held: Vec<S>,
    /// The silent look the blow was aimed with: the moves keep telling it until the blow goes.
    held_look: Option<(f32, f32)>,
    /// The sprint stopped for the blow, to start again after it.
    sprint_back: bool,
    /// Jump, Mini jump: the speed to give the player after this tick.
    jump: Option<f64>,
    /// The last two positioned moves sent: (y, on ground).
    sent: [Option<(f64, bool)>; 2],
    /// Where the jump began: the ground the fall ends on.
    from_y: f64,
    /// When the first move of this fall went (a server counts it after its tick).
    fall_at: Option<u64>,
}

thread_local! {
    static CRIT: RefCell<Crit> = RefCell::new(Crit::default());
    /// The packet is Mors' own and already as it should be: `rewrite` leaves its hop alone.
    static RAW: Cell<bool> = const { Cell::new(false) };
    /// The look to tell the server this tick instead of the player's own.
    static LOOK: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
    /// The server was last told a look that isn't the player's: the next move tells it the real one.
    static SPOOFED: Cell<bool> = const { Cell::new(false) };
    /// A look went out this tick.
    static LOOKED: Cell<bool> = const { Cell::new(false) };
    /// Attribute Swap: the slot to give back, and the ticks before.
    static SWAP_BACK: Cell<Option<(i16, u32)>> = const { Cell::new(None) };
    /// Derp's spin, last tick.
    static SPUN: Cell<f32> = const { Cell::new(0.0) };
}

/// Milliseconds on a steady clock.
fn now() -> u64 {
    thread_local! { static START: std::time::Instant = std::time::Instant::now(); }
    START.with(|s| s.elapsed().as_millis() as u64)
}

/// The server is told `yaw`, `pitch` this tick (silent rotations); the camera doesn't turn.
pub(in crate::game) fn set_look(yaw: f32, pitch: f32) {
    LOOK.set(Some((yaw, pitch)));
}

fn send(game: &Game<'_>, packet: S, raw: bool) {
    RAW.set(raw);
    game.send(packet);
    RAW.set(false);
}

fn weapon(item: &str) -> bool {
    ["_sword", "_axe", "_spear", ":mace", ":trident"].iter().any(|w| item.ends_with(w))
}

fn footing(game: &Game<'_>) -> cr::Footing {
    let Some(p) = game.player.as_ref() else { return cr::Footing::default() };
    let effect = |id: &str| game.potions.effects.get(id).is_some();
    cr::Footing {
        on_ground: p.ground.on_ground,
        barred: p.fluids.was_touching_water
            || p.on_climbable
            || p.flying
            || p.fall_flying
            || game.riding.is_some()
            || effect("blindness")
            || effect("levitation")
            || effect("slow_falling"),
        blinking: runtime::with(|rt| rt.registry.is_on(blink::ID)),
    }
}

/// A packet on its way out (from `mors_net::outgoing`): true holds it back for a critical blow.
pub(in crate::game) fn capture(game: &Game<'_>, packet: &S) -> bool {
    let busy = CRIT.with_borrow(|c| c.hop.busy());
    if busy {
        // The blow's own swing goes behind it (a swing first would reset the server's charge).
        return matches!(packet, S::Punch(_))
            && CRIT.with_borrow_mut(|c| {
                let take = c.held.len() == 1;
                if take {
                    c.held.push(packet.clone());
                }
                take
            });
    }
    let S::Attack(a) = packet else { return false };
    // TP Aura's blow: a hop of ours would start from the player's own place, not the server's.
    if runtime::with(|rt| rt.modules.tp_aura.away() || rt.modules.fake_player.is(a.id)) {
        return false;
    }
    if mace_kill(game, a.id) {
        CRIT.with_borrow_mut(|c| {
            c.held = vec![packet.clone()];
            c.held_look = LOOK.get();
            c.from_y = game.player.as_ref().map_or(0.0, |p| p.position.y);
            c.jump = None;
        });
        return true;
    }
    let settings = runtime::with(|rt| {
        let r = &rt.registry;
        r.is_on(cr::ID).then(|| {
            let aura = r.is_on(kill_aura::ID) && rt.modules.kill_aura.striker.last == Some(a.id as u32);
            (
                r.choice(cr::ID, "mode"),
                r.float(cr::ID, "height"),
                r.bool(cr::ID, "weapon"),
                r.bool(cr::ID, "aura") && !aura,
            )
        })
    });
    let Some((mode, height, only_weapon, not_aura)) = settings else { return false };
    if not_aura || !cr::can(footing(game)) {
        return false;
    }
    if only_weapon && !game.held().is_some_and(|st| weapon(&st.item.to_string())) {
        return false;
    }
    // A living target only: a boat, a frame or a crystal takes no critical hit.
    if !game.mobs.iter().any(|m| m.id as i32 == a.id && !m.removed) {
        return false;
    }
    if mode == "packet" && !room(game, height) {
        return false;
    }
    CRIT.with_borrow_mut(|c| {
        c.held = vec![packet.clone()];
        c.held_look = LOOK.get();
        c.from_y = game.player.as_ref().map_or(0.0, |p| p.position.y);
        c.hop.start(mode == "packet", height);
        c.jump = match mode {
            "jump" => Some(cr::JUMP),
            "mini_jump" => Some(cr::MINI_JUMP),
            _ => None,
        };
    });
    true
}

/// Mace Kill: a mace blow on a living target from where a hop can go: the hop started, high
/// enough for the fall wanted (or what room there is above).
fn mace_kill(game: &Game<'_>, target: i32) -> bool {
    use ::mors::core::modules::mace_kill as mk;
    let Some(fall) = runtime::with(|rt| {
        (rt.registry.is_on(mk::ID) && !rt.registry.panicked()).then(|| rt.registry.int(mk::ID, "height"))
    }) else {
        return false;
    };
    if !game.held().is_some_and(|st| &*st.item == "minecraft:mace") || !cr::can(footing(game)) {
        return false;
    }
    if !game.mobs.iter().any(|m| m.id as i32 == target && !m.removed) {
        return false;
    }
    let Some(p) = game.player.as_ref() else { return false };
    let (x, y, z) = (p.position.x.floor() as i32, p.position.y, p.position.z.floor() as i32);
    let clear = |cy: i32| {
        let s = game.world.block(x, cy, z);
        game.res.facts().is_air(s) || !game.res.facts().get(s).full_collision
    };
    // The box raised `dy`: its two blocks (and the one its top reaches into) clear.
    let free = |dy: i64| {
        let foot = (y + dy as f64).floor() as i32;
        (foot..=(y + dy as f64 + 1.8).floor() as i32).all(clear)
    };
    let Some(height) = mk::hop(fall, free) else { return false };
    CRIT.with_borrow_mut(|c| c.hop.start_deep(height, mk::OVER));
    true
}

/// Damage: a hop by packets that lands from `fall` blocks (no blow held); false while one is busy.
pub(in crate::game) fn fall_hop(fall: f64) -> bool {
    CRIT.with_borrow_mut(|c| {
        if c.hop.busy() {
            return false;
        }
        c.held.clear();
        c.hop.start_deep(fall, 0.0);
        true
    })
}

/// Damage's packets mode: a burst of tiny hops in one go, then the ground.
pub(in crate::game) fn burst(game: &Game<'_>, amount: i64) {
    let Some(p) = game.player.as_ref() else { return };
    let (x, y, z) = (p.position.x, p.position.y, p.position.z);
    for _ in 0..65 * amount {
        send(game, S::MovePlayerPos(play::MovePlayerPos { x, y: y + 0.049, z, flags: 0 }), true);
        send(game, S::MovePlayerPos(play::MovePlayerPos { x, y, z, flags: 0 }), true);
    }
    send(game, S::MovePlayerPos(play::MovePlayerPos { x, y, z, flags: 1 }), true);
}

/// Nothing solid over the head for a hop of `height`.
fn room(game: &Game<'_>, height: f64) -> bool {
    let Some(p) = game.player.as_ref() else { return false };
    let top = p.position.y + 1.8 + height;
    let (x, z) = (p.position.x.floor() as i32, p.position.z.floor() as i32);
    let s = game.world.block(x, top.floor() as i32, z);
    game.res.facts().is_air(s) || !game.res.facts().get(s).full_collision
}

/// Before the client's tick: the sprint stopped for the last blow comes back, the held blow goes
/// when its hop is ready (before this tick's moves).
pub(in crate::game) fn tick_pre(game: &mut Game<'_>) {
    let panicked = runtime::with(|rt| rt.registry.panicked());
    let id = game.remote.as_ref().map_or(0, |r| r.entity_id);
    let back = CRIT.with_borrow_mut(|c| std::mem::take(&mut c.sprint_back));
    if back && game.player.as_ref().is_some_and(|p| p.sprinting) {
        // Not raw: Anti Hunger may keep it from going.
        game.send(S::PlayerCommand(play::PlayerCommand { id, action: 1, data: 0 }));
    }
    // Jump, Mini jump: a fall the server has counted (a server tick after its first move) that
    // the next move doesn't end (a blow is judged with the ground of its tick's move).
    let counted = CRIT.with_borrow(|c| c.fall_at.is_some_and(|t| now() >= t + cr::FALL_GAP_MS));
    let fell = counted
        && game.player.as_ref().is_some_and(|p| {
            let next = p.position.y + (p.velocity.y - 0.08) * 0.98;
            !p.ground.on_ground && p.velocity.y < 0.0 && next > CRIT.with_borrow(|c| c.from_y) + 0.01
        });
    let go = CRIT.with_borrow_mut(|c| c.hop.tick_pre(fell, now()));
    // Panic: a held blow goes as it is.
    if panicked && CRIT.with_borrow(|c| !c.held.is_empty()) {
        CRIT.with_borrow_mut(|c| c.hop.clear());
        strike(game);
    } else if go {
        strike(game);
    }
}

/// The held blow goes: the sprint stopped first (a sprinting blow is never critical).
fn strike(game: &Game<'_>) {
    let held = CRIT.with_borrow_mut(|c| {
        c.held_look = None;
        std::mem::take(&mut c.held)
    });
    if held.is_empty() {
        return;
    }
    if game.player.as_ref().is_some_and(|p| p.sprinting) {
        let id = game.remote.as_ref().map_or(0, |r| r.entity_id);
        send(game, S::PlayerCommand(play::PlayerCommand { id, action: 2, data: 0 }), true);
        CRIT.with_borrow_mut(|c| c.sprint_back = true);
    }
    for packet in held {
        send(game, packet, true);
    }
}

/// Super Knockback: the sprint stopped and started again just before the Attack goes.
fn super_knockback(game: &Game<'_>) {
    use ::mors::core::modules::super_knockback as sk;
    let (on, moving) =
        runtime::with(|rt| (rt.registry.is_on(sk::ID) && !rt.registry.panicked(), rt.registry.bool(sk::ID, "moving")));
    if !on {
        return;
    }
    let walking = game.player.as_ref().is_some_and(|p| p.velocity.x.abs() + p.velocity.z.abs() > 0.01);
    if moving && !walking {
        return;
    }
    let id = game.remote.as_ref().map_or(0, |r| r.entity_id);
    send(game, S::PlayerCommand(play::PlayerCommand { id, action: 2, data: 0 }), true);
    send(game, S::PlayerCommand(play::PlayerCommand { id, action: 1, data: 0 }), true);
}

/// Vehicle One Hit: a blow on a boat or a minecart sent `hits` - 1 more times ahead of it.
fn vehicle_one_hit(game: &Game<'_>, target: i32) {
    use ::mors::core::modules::vehicle_one_hit as vo;
    let Some(hits) = runtime::with(|rt| {
        (rt.registry.is_on(vo::ID) && !rt.registry.panicked()).then(|| rt.registry.int(vo::ID, "hits"))
    }) else {
        return;
    };
    let id = target as u32;
    if !(game.boats.iter().any(|b| b.id == id) || game.carts.iter().any(|c| c.id == id)) {
        return;
    }
    REPEATING.set(true);
    for _ in 1..hits {
        send(game, S::Attack(play::Attack { id: target }), true);
        send(game, S::Punch(horizon_protocol::packets::Empty), true);
    }
    REPEATING.set(false);
}

thread_local! {
    /// Vehicle One Hit's own blows are going (none of the blow modules act on them).
    static REPEATING: Cell<bool> = const { Cell::new(false) };
}

/// Attribute Swap: the item for this blow taken in just before its Attack goes.
fn attribute_swap(game: &Game<'_>, target: i32) {
    use ::mors::core::modules::attribute_swap as asw;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(asw::ID) && !r.panicked()).then(|| {
            (
                r.choice(asw::ID, "mode") == "slot",
                r.int(asw::ID, "slot") as usize,
                r.bool(asw::ID, "shield"),
                r.bool(asw::ID, "mace"),
                r.bool(asw::ID, "fire"),
                r.int(asw::ID, "back") as u32,
            )
        })
    });
    let Some((fixed, slot, shield, mace, fire, back)) = o else { return };
    let held = game.selected;
    let to = if fixed {
        Some(slot.clamp(1, 9) - 1).filter(|&s| s != held)
    } else {
        let items: Vec<asw::Item> = (0..9)
            .filter_map(|i| {
                game.stack_in(i).map(|s| asw::Item {
                    slot: i,
                    id: s.item.to_string(),
                    fire_aspect: s.enchantment_level("minecraft:fire_aspect"),
                })
            })
            .collect();
        let mob = game.mobs.iter().find(|m| m.id as i32 == target);
        let blow = asw::Blow {
            target_blocking: mob
                .is_some_and(|m| m.extra.use_animation == horizon_core::use_animation::UseAnimation::Block),
            target_burning: mob.is_some_and(|m| m.fire_ticks > 0),
            falling: game.player.as_ref().map_or(0.0, |p| p.fall_distance),
        };
        asw::smart(&items, blow, held, shield, mace, fire)
    };
    let Some(to) = to else { return };
    send(game, S::SetCarriedItem(play::SetCarriedItem { slot: to as i16 }), true);
    SWAP_BACK.set(Some((held as i16, back)));
}

/// After the client's tick (Panic too): Jump's jump, the look Derp wants next tick.
pub(in crate::game) fn tick_post(game: &mut Game<'_>) {
    if let Some((slot, left)) = SWAP_BACK.get() {
        if left == 0 {
            SWAP_BACK.set(None);
            send(game, S::SetCarriedItem(play::SetCarriedItem { slot }), true);
        } else {
            SWAP_BACK.set(Some((slot, left - 1)));
        }
    }
    let (panicked, derp_on) = runtime::with(|rt| (rt.registry.panicked(), rt.registry.is_on(derp::ID)));
    if game.player.is_none() || game.remote.is_none() {
        CRIT.with_borrow_mut(|c| *c = Crit::default());
        LOOK.set(None);
        SPOOFED.set(false);
        return;
    }
    if let Some(speed) = CRIT.with_borrow_mut(|c| c.jump.take())
        && let Some(p) = game.player.as_mut()
        && p.ground.on_ground
    {
        p.velocity.y = speed;
    }
    // Next tick's look.
    if derp_on && !panicked {
        let (yaw, pitch, speed, jitter, t) = runtime::with(|rt| {
            let r = &rt.registry;
            (
                r.choice(derp::ID, "yaw"),
                r.choice(derp::ID, "pitch"),
                r.int(derp::ID, "speed") as f32,
                r.int(derp::ID, "jitter") as f32,
                rt.modules.server_ticks,
            )
        });
        if let Some((y, p)) = derp::look(yaw, pitch, t, speed, jitter, game.yaw, game.pitch, SPUN.get()) {
            SPUN.set(y);
            LOOK.set(Some((y, p)));
        }
    }
}

/// A play packet going to the server, after the hooks let it go: the hop and the look put on it.
pub(in crate::game) fn rewrite(game: &Game<'_>, packet: S) -> S {
    let packet = changed(game, packet);
    // Packet Logger: what really goes, after every change.
    if runtime::with(|rt| rt.registry.is_on(::mors::core::modules::packet_logger::ID)) {
        crate::game::mors_bus::packet_log(true, format!("{packet:?}"));
    }
    packet
}

fn changed(game: &Game<'_>, mut packet: S) -> S {
    if let S::Attack(a) = &packet
        && !REPEATING.get()
    {
        attribute_swap(game, a.id);
        super_knockback(game);
        vehicle_one_hit(game, a.id);
        crate::game::mors_world::lock_on(game, a.id as u32);
        crate::game::remote::mors_net::backtrack_hit(game, a.id as u32);
    }
    // Build Height: the top face of a block at the build limit becomes its bottom face.
    if let S::UseItemOn(u) = &mut packet
        && u.face == 1
        && u.pos[1] >= game.world.shape.max_y() - 1
        && runtime::with(|rt| rt.registry.is_on(::mors::core::modules::build_height::ID) && !rt.registry.panicked())
    {
        u.face = 0;
        u.cursor[1] = 0.0;
    }
    if matches!(packet, S::ClientTickEnd(_)) {
        tick_end(game);
        return packet;
    }
    let positioned = matches!(packet, S::MovePlayerPos(_) | S::MovePlayerPosRot(_));
    let moving = positioned || matches!(packet, S::MovePlayerRot(_) | S::MovePlayerStatus(_));
    if !moving {
        return packet;
    }
    if !RAW.get() {
        let (hop, airborne) =
            CRIT.with_borrow_mut(|c| (if positioned { c.hop.on_move(now()) } else { None }, c.hop.airborne()));
        let set = |y: &mut f64, flags: &mut u8| {
            if let Some((dy, ground)) = hop {
                *y += dy;
                *flags = (*flags & !1) | u8::from(ground);
            }
        };
        match &mut packet {
            S::MovePlayerPos(m) => set(&mut m.y, &mut m.flags),
            S::MovePlayerPosRot(m) => set(&mut m.y, &mut m.flags),
            S::MovePlayerRot(play::MovePlayerRot { flags, .. })
            | S::MovePlayerStatus(play::MovePlayerStatus { flags })
                if airborne =>
            {
                *flags &= !1
            }
            _ => {}
        }
    }
    let sent = match &packet {
        S::MovePlayerPos(m) => Some((m.y, m.flags & 1 != 0)),
        S::MovePlayerPosRot(m) => Some((m.y, m.flags & 1 != 0)),
        _ => None,
    };
    if let Some(s) = sent {
        CRIT.with_borrow_mut(|c| {
            let falling = !s.1 && c.sent[1].is_some_and(|(y, _)| s.0 < y);
            c.fall_at = if falling { c.fall_at.or(Some(now())) } else { None };
            c.sent = [c.sent[1], Some(s)];
        });
    }
    clamped(look(game, packet))
}

/// The pitch the server is told stays within ±90° (No Pitch Limit's view goes past it).
fn clamped(mut packet: S) -> S {
    match &mut packet {
        S::MovePlayerPosRot(m) => m.pitch = m.pitch.clamp(-90.0, 90.0),
        S::MovePlayerRot(m) => m.pitch = m.pitch.clamp(-90.0, 90.0),
        _ => {}
    }
    packet
}

/// The client's tick ends: what this tick still owes the server goes before its `ClientTickEnd`
/// (a server takes one position between two tick ends): the hop's move the game didn't send, the
/// look if no move carried it.
fn tick_end(game: &Game<'_>) {
    crate::game::remote::mors_tp::tick_end(game);
    if let Some((dy, ground)) = CRIT.with_borrow_mut(|c| c.hop.tick_end(now()))
        && let Some(p) = game.player.as_ref()
    {
        let (x, y, z) = (p.position.x, p.position.y, p.position.z);
        send(game, S::MovePlayerPos(play::MovePlayerPos { x, y: y + dy, z, flags: u8::from(ground) }), true);
    }
    if (LOOK.get().is_some() || SPOOFED.get()) && !LOOKED.get() {
        // Mid-hop the server must keep seeing the player off the ground.
        let ground =
            game.player.as_ref().is_some_and(|p| p.ground.on_ground) && !CRIT.with_borrow(|c| c.hop.airborne());
        send(
            game,
            S::MovePlayerRot(play::MovePlayerRot { yaw: game.yaw, pitch: game.pitch, flags: u8::from(ground) }),
            true,
        );
    }
    LOOK.set(None);
    LOOKED.set(false);
}

/// The look the server is told: the wanted one, or the player's own after a spoofed one.
fn look(game: &Game<'_>, packet: S) -> S {
    // A held blow's silent look stays until the blow goes.
    let wanted = LOOK.get().or_else(|| CRIT.with_borrow(|c| c.held_look.filter(|_| !c.held.is_empty())));
    let (yaw, pitch, spoofed) = match wanted {
        Some((y, p)) => (y, p, true),
        None if SPOOFED.get() => (game.yaw, game.pitch, false),
        None => return packet,
    };
    LOOKED.set(true);
    SPOOFED.set(spoofed);
    match packet {
        S::MovePlayerPos(m) => {
            S::MovePlayerPosRot(play::MovePlayerPosRot { x: m.x, y: m.y, z: m.z, yaw, pitch, flags: m.flags })
        }
        S::MovePlayerPosRot(m) => S::MovePlayerPosRot(play::MovePlayerPosRot { yaw, pitch, ..m }),
        S::MovePlayerRot(m) => S::MovePlayerRot(play::MovePlayerRot { yaw, pitch, ..m }),
        S::MovePlayerStatus(m) => S::MovePlayerRot(play::MovePlayerRot { yaw, pitch, flags: m.flags }),
        other => other,
    }
}
