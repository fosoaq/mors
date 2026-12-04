// Looks, the game side: Jump Circles, Target ESP, Hit Particles, Hit Sound. Added as
// `game::mors_looks`. Their light is drawn by Mors' own render pipelines (lib.rs registers them,
// world.rs submits the scene's sprites).
use crate::game::Game;
use ::mors::core::modules::{hit_particles as hp, hit_sound as hs, jump_circles as jc, kill_aura, target_esp as te, tp_aura};
use ::mors::core::runtime;
use ::mors::core::scene::Scene;
use ::mors::core::world::Entity;
use std::cell::RefCell;

thread_local! {
    /// Entities the player hit since the last tick (the Attack packets as they went).
    static HITS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    /// Entities the server said were hurt since the last tick.
    static HURT: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// An Attack on its way to the server (net.rs, as it goes).
pub(in crate::game) fn attacked(id: i32) {
    if id >= 0 {
        HITS.with_borrow_mut(|h| h.push(id as u32));
    }
}

/// A server packet: whose hurt it tells.
pub(in crate::game) fn packet(packet: &horizon_protocol::packets::play::Clientbound) {
    use horizon_protocol::packets::play::Clientbound as C;
    let id = match packet {
        C::DamageEvent(d) => d.id,
        C::HurtAnimation(h) => h.id,
        _ => return,
    };
    if id >= 0 {
        HURT.with_borrow_mut(|h| h.push(id as u32));
    }
}

/// Once a tick.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let hits = HITS.with_borrow_mut(std::mem::take);
    let hurt = HURT.with_borrow_mut(std::mem::take);
    let now = now_ms();
    if runtime::with(|rt| rt.registry.panicked()) {
        runtime::with(|rt| rt.modules.jump_circles.clear());
        return;
    }
    jumps(game, now);
    for &id in &hits {
        runtime::with(|rt| rt.modules.target_esp.attacked(id, now));
        sparks(game, id);
    }
    sounds(game, &hits, &hurt, now);
}

fn jumps(game: &Game<'_>, now: u64) {
    let (on, others, duration) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(jc::ID), r.bool(jc::ID, "others"), (r.float(jc::ID, "duration") * 1000.0) as u64)
    });
    if !on {
        runtime::with(|rt| rt.modules.jump_circles.clear());
        return;
    }
    let mut seen = Vec::new();
    if let Some(p) = game.player.as_ref() {
        seen.push(jc::Footing { id: p.entity_id as u32, on_ground: p.ground.on_ground, feet: [p.position.x, p.position.y, p.position.z] });
    }
    if others {
        let own = game.player.as_ref().map(|p| p.entity_id as u32);
        for m in game.mobs.iter().filter(|m| !m.removed && m.kind.id == "minecraft:player" && Some(m.id) != own) {
            seen.push(jc::Footing { id: m.id, on_ground: m.on_ground, feet: [m.position.x, m.position.y, m.position.z] });
        }
    }
    runtime::with(|rt| rt.modules.jump_circles.tick(&seen, now, duration));
}

/// Hit Particles: a burst of the game's sparks on what was hit.
fn sparks(game: &mut Game<'_>, id: u32) {
    use horizon_client::particles::{ParticleOptions, ParticleType};
    let Some((kind, amount, spread)) = runtime::with(|rt| {
        let r = &rt.registry;
        r.is_on(hp::ID).then(|| (r.choice(hp::ID, "kind").to_owned(), r.float(hp::ID, "amount"), r.float(hp::ID, "spread")))
    }) else {
        return;
    };
    let Some(m) = game.mobs.iter().find(|m| m.id == id && !m.removed) else { return };
    let b = m.bounds();
    let (lo, hi) = (b.min_position(), b.max_position());
    let middle = [(lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, (lo.z + hi.z) / 2.0];
    let (width, height) = (hi.x - lo.x, hi.y - lo.y);
    let types: &[ParticleType] = match kind.as_str() {
        "Enchanted" => &[ParticleType::EnchantedHit],
        "Both" => &[ParticleType::Crit, ParticleType::EnchantedHit],
        _ => &[ParticleType::Crit],
    };
    let mut dice = hp::Dice::new(now_ms() ^ u64::from(id) << 32);
    for ty in types {
        let options = ParticleOptions::simple(*ty);
        for s in hp::burst(amount, spread, width, height, &mut dice) {
            let at = [middle[0] + s.offset[0], middle[1] + s.offset[1], middle[2] + s.offset[2]];
            game.particles.add(&options, at, s.velocity);
        }
    }
}

/// Hit Sound: at the hit, or when the server says it hurt.
fn sounds(game: &mut Game<'_>, hits: &[u32], hurt: &[u32], now: u64) {
    let Some((event, volume, pitch, variation)) = runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(hs::ID) {
            return None;
        }
        let confirmed = r.bool(hs::ID, "confirmed");
        let state = &mut rt.modules.hit_sound;
        let mut due = hits.iter().filter(|&&id| state.attacked(id, now, confirmed)).count();
        due += hurt.iter().filter(|&&id| state.hurt(id, now)).count();
        (due > 0 && state.may_play(now, r.int(hs::ID, "gap") as u64)).then(|| {
            (hs::event(r.choice(hs::ID, "sound")), r.int(hs::ID, "volume") as f32 / 100.0, r.float(hs::ID, "pitch") as f32, r.float(hs::ID, "variation") as f32)
        })
    }) else {
        return;
    };
    let seed = game.audio.next_sound_seed();
    // -1..1 from the seed: each hit a little different.
    let wobble = ((seed % 2001) as f32 / 1000.0 - 1.0) * variation;
    game.audio.play_on_seeded(horizon_client::sound_engine::MASTER, event, None, volume, (pitch + wobble).clamp(0.25, 4.0), seed);
}

/// The frame's sprites: Jump Circles' rings and Target ESP's droplets.
pub(in crate::game) fn scene(es: &[Entity], eye: [f64; 3], scene: &mut Scene) {
    let now = now_ms();
    let target = runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(te::ID) {
            return None;
        }
        let aura = r.is_on(kill_aura::ID).then(|| rt.modules.kill_aura.striker.last).flatten();
        let away = (r.is_on(tp_aura::ID) && rt.modules.tp_aura.away()).then_some(rt.modules.tp_aura.target);
        let remember = (r.float(te::ID, "remember") * 1000.0) as u64;
        aura.or(away).or_else(|| rt.modules.target_esp.recent(now, remember))
    });
    let shown = target.and_then(|id| es.iter().find(|e| e.id == id && e.alive)).map(|e| te::Target { id: e.id, min: e.min, max: e.max });
    runtime::with(|rt| {
        rt.modules.target_esp.follow(shown, now);
        let r = &rt.registry;
        if r.panicked() || r.is_on(::mors::core::modules::hide::ID) {
            return;
        }
        jc::draw(r, &rt.modules.jump_circles, now, scene);
        te::draw(r, &rt.modules.target_esp, eye, now, scene);
    });
}
