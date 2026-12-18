// TP Aura, the game side. Added as `game::remote::mors_tp`. The route and the trip are the
// core's; here the cells are read, the hops sent (one a tick, before its `ClientTickEnd`: a
// server takes one position between two) and the blow struck.
use crate::game::Game;
use ::mors::core::modules::{kill_aura as ka, tp_aura as tp};
use ::mors::core::runtime;
use horizon_protocol::packets::{
    Empty,
    play::{self, Clientbound as C, Serverbound as S},
};
use std::cell::Cell;

/// Cells a search looks at before giving a target up.
const SEARCH: usize = 6000;
/// Ticks of rest after a target with no route, and after the server's own teleport.
const FAILED: u32 = 20;
const SET_BACK: u32 = 40;
const EYE: f64 = 1.62;

thread_local! {
    /// The hop waiting for the tick's end, and a hop on its way (the held moves let it pass).
    static HOP: Cell<Option<([f64; 3], f32, f32)>> = const { Cell::new(None) };
    static OWN: Cell<bool> = const { Cell::new(false) };
    /// The waiting hop goes down; the height of the hop before.
    static DOWN: Cell<bool> = const { Cell::new(false) };
    static LAST: Cell<Option<f64>> = const { Cell::new(None) };
}

/// A move of the game's own is kept from the server: it is somewhere else there.
pub(in crate::game) fn holds_moves() -> bool {
    // Also while the last hop waits: a server takes one position between two tick ends.
    !OWN.get() && (HOP.get().is_some() || runtime::with(|rt| rt.modules.tp_aura.away()))
}

/// A teleport by the server ends the trip (the game answers it and moves the player there).
pub(in crate::game) fn packet(packet: &C) {
    if matches!(packet, C::PlayerPosition(_)) {
        runtime::with(|rt| {
            if rt.modules.tp_aura.away() {
                rt.modules.tp_aura.reset(SET_BACK);
            }
        });
        HOP.set(None);
    }
}

/// The waiting hop goes, before the tick's `ClientTickEnd`. Off the ground, unless it goes down:
/// that one says it landed, so no fall adds up.
pub(in crate::game) fn tick_end(game: &Game<'_>) {
    let Some((to, yaw, pitch)) = HOP.take() else { return };
    let flags = u8::from(DOWN.take());
    OWN.set(true);
    game.send(S::MovePlayerPosRot(play::MovePlayerPosRot { x: to[0], y: to[1], z: to[2], yaw, pitch, flags }));
    OWN.set(false);
}

fn target_box(game: &Game<'_>, id: u32) -> Option<([f64; 3], [f64; 3])> {
    let m = game.mobs.iter().find(|m| m.id == id && !m.removed && m.alive())?;
    let (a, b) = (m.bounds().min_position(), m.bounds().max_position());
    Some(([a.x, a.y, a.z], [b.x, b.y, b.z]))
}

fn middle(b: ([f64; 3], [f64; 3])) -> [f64; 3] {
    std::array::from_fn(|k| (b.0[k] + b.1[k]) / 2.0)
}

/// A player standing at `feet` reaches the box and sees it.
fn reaches(game: &Game<'_>, feet: [f64; 3], b: ([f64; 3], [f64; 3]), reach: f64) -> bool {
    let eye = [feet[0], feet[1] + EYE, feet[2]];
    if ka::box_distance(eye, b.0, b.1) > reach {
        return false;
    }
    let near: [f64; 3] = std::array::from_fn(|k| eye[k].clamp(b.0[k], b.1[k]));
    let d: [f64; 3] = std::array::from_fn(|k| near[k] - eye[k]);
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    len < 1e-3 || game.clip_ray(eye, d.map(|v| v / len), len - 1e-3).is_none()
}

/// A route to a place the target can be struck from, as hops.
fn plan(game: &Game<'_>, target: u32, reach: f64, step: f64) -> Option<Vec<[f64; 3]>> {
    let b = target_box(game, target)?;
    let p = game.player.as_ref()?;
    let start = [p.position.x, p.position.y, p.position.z];
    if reaches(game, start, b, reach) {
        return Some(vec![start]);
    }
    let blocks = game.mob_world_base(&[]);
    // Free: no collision here, and none from below reaching up into it (a fence, a wall).
    let mut free = |c: tp::Cell| {
        blocks.block_collision_boxes(c[0], c[1], c[2]).is_empty()
            && !blocks
                .block_collision_boxes(c[0], c[1] - 1, c[2])
                .iter()
                .any(|b| b.max_position().y > f64::from(c[1]) + 1e-3)
    };
    // A little inside the reach: the target moves while the hops go.
    let goal = |c: tp::Cell| reaches(game, tp::stand(c), b, reach - 0.4);
    let cells = tp::search(&mut free, tp::cell_of(start), middle(b), goal, SEARCH)?;
    tp::hops(&mut free, start, &cells, step)
}

struct Settings {
    on: bool,
    range: f64,
    reach: f64,
    stay: bool,
    hold: u32,
    step: f64,
    delay: u32,
    players: bool,
    mobs: bool,
}

fn settings() -> Settings {
    runtime::with(|rt| {
        let r = &rt.registry;
        Settings {
            on: r.is_on(tp::ID) && !r.panicked(),
            range: r.float(tp::ID, "range"),
            reach: r.float(tp::ID, "reach"),
            stay: r.choice(tp::ID, "after") == "stay",
            hold: r.int(tp::ID, "hold") as u32,
            step: r.float(tp::ID, "step"),
            delay: r.int(tp::ID, "delay") as u32,
            players: r.bool(tp::ID, "players"),
            mobs: r.bool(tp::ID, "mobs"),
        }
    })
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let alive = game.player.is_some() && game.remote.is_some() && !matches!(game.screen, crate::game::Screen::Dead);
    if !alive || game.riding.is_some() || game.spectator() {
        runtime::with(|rt| rt.modules.tp_aura.reset(0));
        HOP.set(None);
        return;
    }
    let s = settings();
    let (phase, target) = runtime::with(|rt| (rt.modules.tp_aura.phase, rt.modules.tp_aura.target));
    if phase == tp::Phase::Idle {
        if s.on && crate::game::remote::mors_combat::in_world(game, false) {
            engage(game, &s);
        }
        return;
    }
    let seen = target_box(game, target);
    let go_on = s.on && seen.is_some();
    let act = runtime::with(|rt| rt.modules.tp_aura.tick(go_on, s.hold, s.stay, s.delay));
    match act {
        tp::Act::Nothing => {}
        tp::Act::Hop(to) => hop(game, to, seen),
        tp::Act::Land(to) => land(game, to),
        tp::Act::Strike => {
            let Some(b) = seen else { return };
            // The server has the player at the last hop (the first point if none went).
            let feet = runtime::with(|rt| rt.modules.tp_aura.there());
            let Some(feet) = feet else { return };
            if strike(game, target, feet, b, s.reach) {
                let act = runtime::with(|rt| rt.modules.tp_aura.struck(s.stay, s.delay));
                if let tp::Act::Land(to) = act {
                    land(game, to);
                }
            }
        }
    }
}

fn engage(game: &mut Game<'_>, s: &Settings) {
    let Some((id, ..)) = crate::game::remote::mors_combat::enemy(game, s.range, s.players, s.mobs) else { return };
    // Only a charged blow is worth the trip.
    if !charged(game) {
        return;
    }
    match plan(game, id, s.reach, s.step) {
        Some(path) => {
            LAST.set(path.first().map(|p| p[1]));
            runtime::with(|rt| rt.modules.tp_aura.start(id, path, s.hold));
        }
        None => runtime::with(|rt| rt.modules.tp_aura.reset(FAILED)),
    }
}

fn charged(game: &mut Game<'_>) -> bool {
    let speed = game.main_hand_attack_speed();
    game.using.is_none() && !game.hands_busy() && game.hand_strength.scale(0.0, speed) >= 1.0
}

fn hop(game: &Game<'_>, to: [f64; 3], seen: Option<([f64; 3], [f64; 3])>) {
    let from = LAST.get().unwrap_or(to[1]);
    DOWN.set(to[1] < from - 1e-6);
    LAST.set(Some(to[1]));
    let (yaw, pitch) = seen.map_or((game.yaw, game.pitch), |b| {
        let (yaw, pitch) = ka::look_at([to[0], to[1] + EYE, to[2]], middle(b));
        (ka::unwrap_yaw(game.yaw, yaw), pitch.clamp(-90.0, 90.0))
    });
    HOP.set(Some((to, yaw, pitch)));
}

fn land(game: &mut Game<'_>, to: [f64; 3]) {
    LAST.set(None);
    if let Some(p) = game.player.as_mut() {
        (p.position.x, p.position.y, p.position.z) = (to[0], to[1], to[2]);
        (p.velocity.x, p.velocity.y, p.velocity.z) = (0.0, 0.0, 0.0);
    }
}

/// The blow from the server's place, as Kill Aura strikes, if charged and in reach.
fn strike(game: &mut Game<'_>, id: u32, feet: [f64; 3], b: ([f64; 3], [f64; 3]), reach: f64) -> bool {
    if HOP.get().is_some() || !charged(game) || !reaches(game, feet, b, reach) {
        return false;
    }
    let distance = ka::box_distance([feet[0], feet[1] + EYE, feet[2]], b.0, b.1);
    if !game.remote_attack_entity(id as i32, distance) {
        return false;
    }
    game.swing_arm();
    game.send(S::Punch(Empty));
    true
}
