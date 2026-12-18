// Spear Kill, the game side: with a spear charging and the attack key held, the player's velocity
// follows the lunge (core `spear_kill`) at the mob looked at. Added as `game::mors_spear`.
use crate::game::Game;
use ::mors::core::modules::spear_kill as sk;
use ::mors::core::runtime;

/// The spear's delay and the tick its damage window ends, for the stack in use.
fn timing(game: &Game<'_>, slot: usize) -> Option<(i32, i32)> {
    let stack = game.stack_in(slot)?;
    let info = game.items().get(&stack.item);
    let t = horizon_client::spear::UseTiming::of_stack(&stack, info.and_then(|i| i.kinetic_timing))?;
    Some((t.delay_ticks, t.delay_ticks + t.damage_conditions.map_or(0, |d| d.max_duration_ticks)))
}

/// The mob looked at and how far its lunge has to go (the distance to it less the reach).
fn target(game: &Game<'_>, max: f64, reach: f64) -> Option<([f64; 3], f64)> {
    let (eye, dir) = game.aim()?;
    let me = game.player.as_ref().map(|p| p.entity_id as i64);
    let mut best: Option<f64> = None;
    for m in &game.mobs {
        if m.removed
            || !m.alive()
            || Some(m.id as i64) == me
            || Some(m.id) == game.riding
            || crate::game::mors_world::not_target(game, m.id)
        {
            continue;
        }
        if let Some(t) = crate::game::ray_box(eye, dir, max, m.bounds())
            && best.is_none_or(|b| t < b)
            && game.clip_ray(eye, dir, t).is_none()
        {
            best = Some(t);
        }
    }
    let d = best? - reach;
    (d > 0.0).then_some((dir, d))
}

/// Once a client tick.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let (on, max, speed, reach) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(sk::ID), r.float(sk::ID, "distance"), r.float(sk::ID, "speed"), r.float(sk::ID, "reach"))
    });
    let spear = if on { game.using.and_then(|(slot, used)| timing(game, slot).map(|t| (t, used))) } else { None };
    let Some(((delay, end), used)) = spear else {
        runtime::with(|rt| rt.modules.spear_kill.moves.clear());
        return;
    };
    if game.player.is_none() {
        return;
    }
    let phase = sk::phase(used as i32, delay, end);
    if phase == sk::Phase::Waiting {
        runtime::with(|rt| rt.modules.spear_kill.moves.clear());
        return;
    }
    let next = runtime::with(|rt| rt.modules.spear_kill.moves.pop_front());
    if let Some(v) = next {
        if let Some(p) = game.player.as_mut() {
            p.velocity.x = v[0];
            p.velocity.y = v[1];
            p.velocity.z = v[2];
        }
        return;
    }
    if phase != sk::Phase::Active || !(game.agent_mouse_holds[0] || game.input_holds("key.attack")) {
        return;
    }
    if let Some((dir, d)) = target(game, max, reach) {
        log::info!("Mors: spear lunge of {d:.1} blocks at tick {used} (delay {delay}, window ends {end})");
        runtime::with(|rt| rt.modules.spear_kill.moves = sk::lunge(d, dir, speed).into());
    }
}
