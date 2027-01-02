// Packet modules, the game side: Velocity (the knockback a packet gave, cut before the next
// tick moves the player), NoFall (the ground flag sent while falling), Anti Hunger and Blink
// (packets on their way to the server, held back or dropped). Added as `game::remote::mors_net`.
use crate::game::Game;
use ::mors::core::modules::{anti_hunger as ah, auto_sign, blink, no_fall as nf, velocity as vel};
use ::mors::core::runtime;
use horizon_protocol::packets::play::{self, Clientbound as C, Serverbound as S};
use std::cell::RefCell;
use std::ops::ControlFlow;

/// A push the server gave: the speed it leaves and the speed Velocity wants instead.
#[derive(Clone, Copy)]
struct Knock {
    after: [f64; 3],
    wanted: [f64; 3],
}

#[derive(Default)]
struct Held {
    packets: Vec<S>,
    /// Where the player was when Blink started holding (Cancel puts them back there).
    start: Option<[f64; 3]>,
    on: bool,
    ticks: u32,
    /// Sending the held packets: they pass the hook.
    flushing: bool,
    /// Letting the held packets go (Blink ended, a pulse, the limit), a few a tick until none.
    releasing: bool,
}

thread_local! {
    static KNOCK: RefCell<Option<Knock>> = const { RefCell::new(None) };
    static HELD: RefCell<Held> = RefCell::new(Held::default());
    /// Ping Spoof: pongs held back, with the time each goes.
    static PONGS: RefCell<Vec<(u64, horizon_protocol::packets::configuration::Ping)>> = const { RefCell::new(Vec::new()) };
    /// Ping Spoof is sending a held pong: it passes the hook.
    static PONG_SENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Auto Sign: the editor's own text for this sign is dropped (Auto Sign's goes instead).
    static DROP_SIGN: RefCell<Option<[i32; 3]>> = const { RefCell::new(None) };
}

/// Auto Sign: a sign editor just opened gets the text and closes.
fn auto_sign(game: &mut Game<'_>) {
    let Some(edit) = game.sign_edit.as_ref() else { return };
    let (pos, front) = ([edit.pos.0, edit.pos.1, edit.pos.2], edit.front);
    let lines = runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(auto_sign::ID) {
            return None;
        }
        if r.choice(auto_sign::ID, "mode") == "text" {
            Some(["line1", "line2", "line3", "line4"].map(|l| r.text(auto_sign::ID, l).to_owned()))
        } else {
            rt.modules.last_sign.clone()
        }
    });
    let Some(lines) = lines.filter(|l| l.iter().any(|s| !s.is_empty())) else { return };
    DROP_SIGN.with_borrow_mut(|d| *d = Some(pos));
    game.close_sign_editor();
    DROP_SIGN.with_borrow_mut(|d| *d = None);
    HELD.with_borrow_mut(|h| h.flushing = true);
    game.send(S::SignUpdate(play::SignUpdate { pos, lines, front }));
    HELD.with_borrow_mut(|h| h.flushing = false);
}

fn velocity_of(game: &Game<'_>) -> Option<[f64; 3]> {
    game.player.as_ref().map(|p| [p.velocity.x, p.velocity.y, p.velocity.z])
}

/// A packet from the server, before the game applies it: Velocity notes a push on the player.
pub(in crate::game) fn packet(game: &Game<'_>, packet: &C) {
    teleported(packet);
    setback_off(packet);
    let Some(before) = velocity_of(game) else { return };
    let (on, kb, h, v, ex, eh, ev) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(vel::ID),
            r.bool(vel::ID, "knockback"),
            r.int(vel::ID, "horizontal"),
            r.int(vel::ID, "vertical"),
            r.bool(vel::ID, "explosions"),
            r.int(vel::ID, "explosion_horizontal"),
            r.int(vel::ID, "explosion_vertical"),
        )
    });
    if !on {
        return;
    }
    let own = game.remote.as_ref().map(|r| r.entity_id);
    let knock = match packet {
        C::SetEntityMotion(p) if kb && Some(p.id) == own => {
            Some(Knock { after: p.velocity, wanted: vel::scaled([0.0; 3], p.velocity, h, v) })
        }
        C::AddEntityMotion(p) if ex && Some(p.id) == own => Some(Knock {
            after: [before[0] + p.impulse[0], before[1] + p.impulse[1], before[2] + p.impulse[2]],
            wanted: vel::scaled(before, p.impulse, eh, ev),
        }),
        _ => None,
    };
    if knock.is_some() {
        KNOCK.with_borrow_mut(|k| *k = knock);
    }
}

/// The server moved the player back: NoClip and Phase turn off, if so set.
fn setback_off(packet: &C) {
    use ::mors::core::modules::{no_clip, phase};
    if !matches!(packet, C::PlayerPosition(_)) {
        return;
    }
    runtime::with(|rt| {
        for id in [no_clip::ID, phase::ID] {
            if rt.registry.is_on(id)
                && rt.registry.bool(id, "setback_off")
                && let Some(i) = rt.registry.index(id)
            {
                rt.registry.set_on(i, false);
                let name = ::mors::core::lang::tr(rt.registry.info(i).name);
                rt.registry.notify(
                    ::mors::core::registry::NoticeKind::Warn,
                    ::mors::core::lang::trf("{name}: the server set you back", &[("name", &name)]),
                );
            }
        }
    });
}

/// Ping Spoof: a pong held back, sent once its time comes (`PONGS`, in `tick`).
fn hold_pong(packet: &S) -> bool {
    let S::Pong(p) = packet else { return false };
    if PONG_SENDING.get() {
        return false;
    }
    let delay = ::mors::core::live::ping_delay();
    if delay == 0 {
        return false;
    }
    PONGS.with_borrow_mut(|q| q.push((now_ms() + delay, p.clone())));
    true
}

fn release_pongs(game: &mut Game<'_>) {
    let now = now_ms();
    let due: Vec<horizon_protocol::packets::configuration::Ping> = PONGS.with_borrow_mut(|q| {
        let (due, rest): (Vec<_>, Vec<_>) =
            q.drain(..).partition(|(at, _)| *at <= now || ::mors::core::live::ping_delay() == 0);
        *q = rest;
        due.into_iter().map(|(_, p)| p).collect()
    });
    for p in due {
        PONG_SENDING.set(true);
        game.send(S::Pong(p));
        PONG_SENDING.set(false);
    }
}

/// Server Spoof: a plugin message on a blocked channel.
fn blocked_channel(packet: &S) -> bool {
    use ::mors::core::modules::server_spoof as ss;
    let S::CustomPayload(p) = packet else { return false };
    runtime::with(|rt| {
        rt.registry.is_on(ss::ID)
            && rt.registry.bool(ss::ID, "block_channels")
            && ss::blocked(rt.registry.list(ss::ID, "channels"), &p.channel)
    })
}

/// What the network thread reads without the lock: Ping Spoof's delay, Server Spoof's brand.
fn live() {
    use ::mors::core::modules::{ping_spoof as ps, server_spoof as ss};
    let (delay, brand) = runtime::with(|rt| {
        let r = &rt.registry;
        let delay = if r.is_on(ps::ID) { r.int(ps::ID, "delay").max(0) as u64 } else { 0 };
        let brand = (r.is_on(ss::ID) && !r.text(ss::ID, "brand").trim().is_empty())
            .then(|| r.text(ss::ID, "brand").trim().to_string());
        (delay, brand)
    });
    ::mors::core::live::set_ping_delay(delay);
    ::mors::core::live::set_brand(brand);
}

/// The server moved the player: Blink's held moves are void (they lead from where it was).
fn teleported(packet: &C) {
    if matches!(packet, C::PlayerPosition(_)) {
        HELD.with_borrow_mut(|h| {
            h.packets.clear();
            h.start = None;
        });
    }
}

/// Before the client's tick: a push still on the player is cut.
pub(in crate::game) fn tick_pre(game: &mut Game<'_>) {
    crate::game::remote::mors_crits::tick_pre(game);
    let Some(k) = KNOCK.with_borrow_mut(Option::take) else { return };
    let Some(p) = game.player.as_mut() else { return };
    let now = [p.velocity.x, p.velocity.y, p.velocity.z];
    if (0..3).all(|i| (now[i] - k.after[i]).abs() < 1e-6) {
        p.velocity.x = k.wanted[0];
        p.velocity.y = k.wanted[1];
        p.velocity.z = k.wanted[2];
    }
}

fn movement(packet: &S) -> bool {
    matches!(packet, S::MovePlayerPos(_) | S::MovePlayerPosRot(_) | S::MovePlayerRot(_) | S::MovePlayerStatus(_))
}

/// A packet on its way to the server: `Break(true)` keeps it from going.
thread_local! {
    /// Offhand Interact's own use is on its way.
    static OFFHAND_USE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Offhand Interact: a main hand's use on a block sent again with the off hand; true cancels the
/// main hand's.
fn offhand_interact(game: &Game<'_>, packet: &S) -> bool {
    use ::mors::core::modules::offhand_interact as oi;
    let S::UseItemOn(u) = packet else { return false };
    if u.hand != 0 || OFFHAND_USE.get() || game.offhand.is_none() {
        return false;
    }
    let Some(cancel) = runtime::with(|rt| {
        (rt.registry.is_on(oi::ID) && !rt.registry.panicked()).then(|| rt.registry.bool(oi::ID, "cancel_main"))
    }) else {
        return false;
    };
    OFFHAND_USE.set(true);
    game.send(S::UseItemOn(play::UseItemOn { hand: 1, sequence: u.sequence + 1, ..u.clone() }));
    OFFHAND_USE.set(false);
    cancel
}

pub(in crate::game) fn outgoing(game: &Game<'_>, packet: &S) -> ControlFlow<bool> {
    if HELD.with_borrow(|h| h.flushing) {
        return ControlFlow::Continue(());
    }
    if crate::game::remote::mors_misc::fake_player_outgoing(packet) {
        return ControlFlow::Break(true);
    }
    if hold_pong(packet) || blocked_channel(packet) {
        return ControlFlow::Break(true);
    }
    if crate::game::remote::mors_inventory::xcarry(packet) {
        return ControlFlow::Break(true);
    }
    // TP Aura: while the server's player is away, the game's own moves would drag it back.
    if movement(packet) && crate::game::remote::mors_tp::holds_moves() {
        return ControlFlow::Break(true);
    }
    if movement(packet) && runtime::with(|rt| rt.registry.is_on(::mors::core::modules::freeze::ID)) {
        return ControlFlow::Break(true);
    }
    if matches!(packet, S::Punch(_)) && runtime::with(|rt| rt.registry.is_on(::mors::core::modules::no_swing::ID)) {
        return ControlFlow::Break(true);
    }
    if no_interact(game, packet) {
        return ControlFlow::Break(true);
    }
    if crate::game::remote::mors_build::ghost_outgoing(game, packet) {
        return ControlFlow::Break(true);
    }
    if offhand_interact(game, packet) {
        return ControlFlow::Break(true);
    }
    if crate::game::remote::mors_dig::packet_mine_outgoing(packet) {
        return ControlFlow::Break(true);
    }
    super::mors_seed_esp::sent(game, packet);
    if crate::game::remote::mors_crits::capture(game, packet) {
        return ControlFlow::Break(true);
    }
    // Packet Canceller: the packets named in its list never go.
    {
        use ::mors::core::modules::{packet_canceller as pc, packet_logger as pl};
        let cancel = runtime::with(|rt| {
            let r = &rt.registry;
            r.is_on(pc::ID) && {
                let debug = format!("{packet:?}");
                let name = pl::name(&debug);
                r.list(pc::ID, "outgoing").iter().any(|n| n.trim().eq_ignore_ascii_case(name))
            }
        });
        if cancel {
            return ControlFlow::Break(true);
        }
    }
    if let S::SignUpdate(u) = packet {
        if DROP_SIGN.with_borrow_mut(|d| d.take_if(|p| *p == u.pos).is_some()) {
            return ControlFlow::Break(true);
        }
        if u.lines.iter().any(|l| !l.is_empty()) {
            runtime::with(|rt| rt.modules.last_sign = Some(u.lines.clone()));
        }
    }
    let (hunger, blink_on) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ah::ID) && r.bool(ah::ID, "sprint"), r.is_on(blink::ID))
    });
    if hunger && matches!(packet, S::PlayerCommand(c) if c.action == 1) {
        return ControlFlow::Break(true);
    }
    // Also while the held moves drain after Blink: the newest go behind them.
    let draining = HELD.with_borrow(|h| !h.packets.is_empty());
    if (blink_on || draining) && game.player.is_some() && movement(packet) {
        HELD.with_borrow_mut(|h| {
            if h.start.is_none() {
                h.start = game.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]);
            }
            h.packets.push(packet.clone());
        });
        return ControlFlow::Break(true);
    }
    if let S::Attack(a) = packet {
        crate::game::mors_looks::attacked(a.id);
    }
    ControlFlow::Continue(())
}

/// Held moves let go a tick: Horizon's server kicks a client sending two positions in one of its
/// ticks, so each tick sends one packet, the last of up to `DRAIN` held ones (a few ticks of
/// walking at once, well within a server's speed check).
const DRAIN: usize = 8;

fn drain(game: &mut Game<'_>) {
    let batch: Vec<S> = HELD.with_borrow_mut(|h| {
        let n = h.packets.len().min(DRAIN);
        h.packets.drain(..n).collect()
    });
    let positioned = batch.iter().rposition(|p| matches!(p, S::MovePlayerPos(_) | S::MovePlayerPosRot(_)));
    let Some(last) = positioned.map(|i| batch[i].clone()).or_else(|| batch.last().cloned()) else { return };
    HELD.with_borrow_mut(|h| h.flushing = true);
    game.send(last);
    HELD.with_borrow_mut(|h| {
        h.flushing = false;
        if h.packets.is_empty() {
            h.start = None;
        }
    });
}

/// Blink cancelled: the held moves dropped and the player put back where it began.
fn cancel(game: &mut Game<'_>) {
    let start = HELD.with_borrow_mut(|h| {
        h.packets.clear();
        h.start.take()
    });
    if let (Some(at), Some(p)) = (start, game.player.as_mut()) {
        p.position.x = at[0];
        p.position.y = at[1];
        p.position.z = at[2];
        p.velocity.x = 0.0;
        p.velocity.y = 0.0;
        p.velocity.z = 0.0;
    }
}

/// After the client's tick (also after Panic: Blink lets its packets go).
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    live();
    probe(game);
    release_pongs(game);
    backtrack_release(game);
    let (on, end, pulse, limit) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(blink::ID),
            r.choice(blink::ID, "end"),
            r.int(blink::ID, "pulse") as u32,
            r.int(blink::ID, "limit") as usize,
        )
    });
    let (was, ticks, held) = HELD.with_borrow_mut(|h| {
        let was = h.on;
        h.on = on;
        h.ticks = if on { h.ticks + 1 } else { 0 };
        (was, h.ticks, h.packets.len())
    });
    if was && !on && end == "cancel" {
        cancel(game);
    } else if held > 0 {
        let start = !on || (pulse > 0 && ticks % pulse == 0) || held >= limit;
        if HELD.with_borrow_mut(|h| {
            h.releasing |= start;
            h.releasing
        }) {
            drain(game);
        }
    }
    HELD.with_borrow_mut(|h| h.releasing &= !h.packets.is_empty());
    no_fall(game);
    auto_sign(game);
}

/// NoFall: while falling, the server hears the player is on the ground (it counts no fall).
fn no_fall(game: &mut Game<'_>) {
    let (on, min, mace, elytra) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(nf::ID), r.float(nf::ID, "min"), r.bool(nf::ID, "mace"), r.bool(nf::ID, "elytra"))
    });
    if !on || game.creative || game.spectator() || game.remote.is_none() {
        return;
    }
    let holding_mace = game.held().is_some_and(|s| s.item.to_string() == "minecraft:mace");
    let Some(p) = game.player.as_ref() else { return };
    if p.ground.on_ground || p.flying || p.fall_distance < min || (p.fall_flying && !elytra) || (mace && holding_mace) {
        return;
    }
    game.send(S::MovePlayerStatus(play::MovePlayerStatus { flags: 1 }));
}

/// No Interact: a right click on a listed block or mob, or a hit No Interact forbids.
fn no_interact(game: &Game<'_>, packet: &S) -> bool {
    use ::mors::core::modules::no_interact as ni;
    let on = runtime::with(|rt| rt.registry.is_on(ni::ID) && !rt.registry.panicked());
    if !on {
        return false;
    }
    let mob = |id: i32| game.mobs.iter().find(|m| !m.removed && m.id as i32 == id);
    match packet {
        S::UseItemOn(u) => {
            let [x, y, z] = u.pos;
            let name = game
                .pack
                .assets
                .registry
                .state(game.world.block(x, y, z))
                .map(|s| s.name.to_string())
                .unwrap_or_default();
            runtime::with(|rt| ni::listed(rt.registry.list(ni::ID, "blocks"), &name))
        }
        S::Interact(i) => {
            mob(i.id).is_some_and(|m| runtime::with(|rt| ni::listed(rt.registry.list(ni::ID, "mobs"), &m.kind.id)))
        }
        S::Attack(a) => {
            let Some(m) = mob(a.id) else { return false };
            let (friends, babies, named) = runtime::with(|rt| {
                let r = &rt.registry;
                (r.bool(ni::ID, "hit_friends"), r.bool(ni::ID, "hit_babies"), r.bool(ni::ID, "hit_named"))
            });
            let friend = friends && m.kind.id == "minecraft:player" && {
                let name = game.remote_player_name(m.id).map(str::to_owned);
                let uuid = game.remote_player_uuid(m.id).map(|u| format!("{u:032x}"));
                name.is_some_and(|n| runtime::with(|rt| rt.registry.is_friend(&n, uuid.as_deref())))
            };
            friend || (babies && m.extra.age < 0) || (named && m.custom_name.is_some())
        }
        _ => false,
    }
}

/// A play packet from the server before the game applies it: `true` drops it (Packet
/// Canceller's incoming list, No Slot Set).
#[derive(Default)]
struct Backtrack {
    /// Held packets and when they came (ms), oldest first.
    held: std::collections::VecDeque<(u64, C)>,
    /// Held packets are being applied: they pass.
    releasing: bool,
}

thread_local! {
    static BACKTRACK: RefCell<Backtrack> = RefCell::new(Backtrack::default());
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Backtrack: the player hit, if it is still on: alive, within range, hit within the window.
fn backtrack_active(game: &Game<'_>) -> Option<u64> {
    use ::mors::core::modules::backtrack as bt;
    let (range, delay, window, target) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(bt::ID) && !r.panicked()).then(|| {
            (
                r.float(bt::ID, "range"),
                r.int(bt::ID, "delay") as u64,
                r.int(bt::ID, "window") as u64,
                rt.modules.backtrack.target,
            )
        })
    })?;
    let (id, at) = target?;
    if now_ms() > at + window {
        return None;
    }
    let me = game.player.as_ref()?.position;
    let m = game.mobs.iter().find(|m| m.id == id && !m.removed && m.alive())?;
    let d = ((m.position.x - me.x).powi(2) + (m.position.y - me.y).powi(2) + (m.position.z - me.z).powi(2)).sqrt();
    (d <= range).then_some(delay)
}

/// The held packets applied, in order: all of them, or those older than `older` ms.
fn backtrack_flush(game: &mut Game<'_>, older: Option<u64>) {
    let now = now_ms();
    loop {
        let next = BACKTRACK.with_borrow_mut(|b| match b.held.front() {
            Some((t, _)) if older.is_none_or(|d| *t + d <= now) => b.held.pop_front().map(|(_, p)| p),
            _ => None,
        });
        let Some(packet) = next else { break };
        BACKTRACK.with_borrow_mut(|b| b.releasing = true);
        let _ = game.apply_packet(packet);
        BACKTRACK.with_borrow_mut(|b| b.releasing = false);
    }
}

/// Backtrack: true holds the packet back; a teleport or the player's death lets the held ones
/// through first.
fn backtrack_hold(game: &mut Game<'_>, packet: &C) -> bool {
    if BACKTRACK.with_borrow(|b| b.releasing) {
        return false;
    }
    let held = BACKTRACK.with_borrow(|b| !b.held.is_empty());
    let flush_first = matches!(packet, C::PlayerPosition(_) | C::Respawn(_) | C::Login(_) | C::Disconnect(_))
        || matches!(packet, C::SetHealth(h) if h.health <= 0.0);
    if flush_first {
        if held {
            backtrack_flush(game, None);
        }
        return false;
    }
    if matches!(packet, C::KeepAlive(_) | C::Ping(_) | C::SystemChat(_) | C::PlayerChat(_) | C::DisguisedChat(_)) {
        return false;
    }
    if !held && backtrack_active(game).is_none() {
        return false;
    }
    BACKTRACK.with_borrow_mut(|b| b.held.push_back((now_ms(), packet.clone())));
    true
}

/// Backtrack, each tick: the held packets older than the delay go; all of them once it stops.
fn backtrack_release(game: &mut Game<'_>) {
    if BACKTRACK.with_borrow(|b| b.held.is_empty()) {
        return;
    }
    let older = backtrack_active(game);
    backtrack_flush(game, older);
}

/// Backtrack: the player hit.
pub(in crate::game) fn backtrack_hit(game: &Game<'_>, id: u32) {
    let mobs = runtime::with(|rt| rt.registry.bool(::mors::core::modules::backtrack::ID, "mobs"));
    if game.mobs.iter().any(|m| m.id == id && (m.kind.id == "minecraft:player" || (mobs && m.is_enemy()))) {
        let now = now_ms();
        runtime::with(|rt| rt.modules.backtrack.target = Some((id, now)));
    }
}

thread_local! {
    /// When the round trip was last asked about.
    static PROBED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Asks the server for a pong every two seconds until it has its own figure in the player list,
/// which comes only with its keepalive, some fifteen seconds in. Ours waits for a tick at both
/// ends, so it reads high and gives way to the server's. A negative time marks the question as
/// ours (the game's own are not).
fn probe(game: &mut Game<'_>) {
    let Some(me) = game.remote.as_ref().map(|r| r.profile) else { return };
    if game.player.is_none()
        || runtime::with(|rt| {
            rt.registry.panicked()
                || (!rt.registry.is_on(::mors::core::modules::hud::ID)
                    && !rt.registry.is_on(::mors::core::modules::better_tab::ID))
        })
    {
        return;
    }
    if game.remote.as_ref().and_then(|r| r.tab_players.get(&me)).is_some_and(|t| t.latency > 0) {
        return;
    }
    let now = now_ms();
    if now.saturating_sub(PROBED.get()) >= 2000 {
        PROBED.set(now);
        game.send(S::PingRequest(horizon_protocol::packets::status::Ping { time: -(now as i64) }));
    }
}

/// The answer to ours: kept from the game, whose chart would read it as its own.
fn probed(game: &Game<'_>, time: i64) -> bool {
    if time >= 0 {
        return false;
    }
    let ms = now_ms().saturating_sub(time.unsigned_abs()).min(60_000) as u32;
    if let Some(me) = game.remote.as_ref().map(|r| r.profile) {
        runtime::with(|rt| {
            let old = rt.modules.own_ping.filter(|(of, _)| *of == me);
            rt.modules.own_ping = Some((me, old.map_or(ms, |(_, old)| (old + ms).div_ceil(2))));
        });
    }
    true
}

pub(in crate::game) fn incoming(game: &mut Game<'_>, packet: &C) -> bool {
    use ::mors::core::modules::{no_slot_set, packet_canceller as pc, packet_logger as pl};
    match packet {
        C::PongResponse(p) if probed(game, p.time) => return true,
        // Another server (or a proxy's next one): measured anew.
        C::Login(_) => {
            PROBED.set(0);
            runtime::with(|rt| {
                rt.modules.own_ping = None;
                rt.modules.tab_pings.clear();
                rt.modules.tps.reset();
            });
        }
        C::PlayerInfoUpdate(p) => {
            runtime::with(|rt| {
                for e in &p.entries {
                    if let Some(lat) = e.latency {
                        rt.modules.tab_pings.record(e.uuid, lat);
                    }
                }
            });
        }
        C::PlayerInfoRemove(p) => {
            runtime::with(|rt| {
                for &u in &p.uuids {
                    rt.modules.tab_pings.remove(u);
                }
            });
        }
        _ => {}
    }
    let (panicked, slot, cancel_any) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.panicked(), r.is_on(no_slot_set::ID), r.is_on(pc::ID) && !r.list(pc::ID, "incoming").is_empty())
    });
    if panicked {
        return false;
    }
    if backtrack_hold(game, packet) {
        return true;
    }
    if cancel_any {
        let debug = format!("{packet:?}");
        let name = pl::name(&debug);
        if runtime::with(|rt| rt.registry.list(pc::ID, "incoming").iter().any(|n| n.trim().eq_ignore_ascii_case(name)))
        {
            return true;
        }
    }
    if let C::SystemChat(p) = packet
        && !p.overlay
        && {
            let said = super::remote_text(&p.content);
            crate::game::mors_chat_game::heard(&said.plain());
            crate::game::mors_claims::incoming(&said.plain(), said.translation_key())
        }
    {
        return true;
    }
    if let Some(what) = exploit(game, packet) {
        runtime::with(|rt| {
            use ::mors::core::modules::anti_exploit as ae;
            if rt.registry.bool(ae::ID, "notify") {
                rt.registry.notify(
                    ::mors::core::registry::NoticeKind::Bad,
                    ::mors::core::lang::trf("Anti Exploit dropped {what}", &[("what", &::mors::core::lang::tr(what))]),
                );
            }
        });
        return true;
    }
    if slot && let C::SetHeldSlot(p) = packet {
        // The server took the slot as changed: it hears the one still held.
        if p.slot as usize != game.selected && game.player.is_some() {
            game.send(S::SetCarriedItem(play::SetCarriedItem { slot: game.selected as i16 }));
        }
        return true;
    }
    false
}

/// Anti Exploit: what a crashing or flinging packet is, if it is one.
fn exploit(game: &Game<'_>, packet: &C) -> Option<&'static str> {
    use ::mors::core::modules::anti_exploit as ae;
    let (on, explosions, particles, max, velocity, demo) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(ae::ID),
            r.bool(ae::ID, "explosions"),
            r.bool(ae::ID, "particles"),
            r.int(ae::ID, "max_particles"),
            r.bool(ae::ID, "velocity"),
            r.bool(ae::ID, "demo"),
        )
    });
    if !on {
        return None;
    }
    let own = game.remote.as_ref().map(|r| r.entity_id);
    match packet {
        C::Explode(p) if explosions && ae::explosion_absurd(p.radius, None) => Some("an explosion"),
        C::LevelParticles(p) if particles && ae::particles_absurd(p.count, max, p.max_speed) => {
            Some("a particle flood")
        }
        C::SetEntityMotion(p) if velocity && Some(p.id) == own && ae::velocity_absurd(p.velocity) => {
            Some("a huge push")
        }
        C::AddEntityMotion(p) if velocity && Some(p.id) == own && ae::velocity_absurd(p.impulse) => Some("a huge push"),
        // GameEvent 5: the demo screen.
        C::GameEvent(p) if demo && p.event == 5 => Some("the demo screen"),
        _ => None,
    }
}
