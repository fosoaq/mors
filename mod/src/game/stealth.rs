//! Stealth: Silent Sneak (`silent_sneak`) and Hearing Ranges (`hearing_ranges`), game side.
//! Added as `crate::game::remote::mors_stealth`.

use crate::game::{Game, Screen};
use ::mors::core::modules::{hearing_ranges as hr, silent_sneak as si};
use ::mors::core::runtime;
use ::mors::core::scene::{Scene, Shape};
use horizon_client::actions::Action;
use horizon_client::extras::Corner;
use horizon_client::extras_hud::Corners;
use horizon_client::hud::HudBatch;
use horizon_protocol::packets::play;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

const SENSOR: &str = "minecraft:sculk_sensor";
const CALIBRATED: &str = "minecraft:calibrated_sculk_sensor";
const WARDEN: &str = "minecraft:warden";
const SENSOR_CHUNKS_PER_TICK: usize = 6;

type ChunkFp = Vec<(u64, u32)>;
thread_local! {
    static SENSOR_CACHE: RefCell<HashMap<[i32; 2], (ChunkFp, Vec<([i32; 3], bool)>)>> =
        RefCell::new(HashMap::new());
}

fn update_sensor_cache(game: &Game<'_>, center: [i32; 2], chunk_range: i32) {
    let reg = game.pack.assets.registry;
    let mut keep = BTreeSet::new();
    let mut to_scan = Vec::new();
    for dcx in -chunk_range..=chunk_range {
        for dcz in -chunk_range..=chunk_range {
            let c = [center[0] + dcx, center[1] + dcz];
            keep.insert(c);
            let Some(chunk) = game.world.chunks.get_chunk(c[0], c[1]) else {
                continue;
            };
            let fp: ChunkFp = chunk
                .sections
                .iter()
                .enumerate()
                .map(|(i, sec)| (i as u64, Arc::as_ptr(sec) as usize as u32))
                .collect();
            let cached = SENSOR_CACHE.with_borrow(|m| m.get(&c).is_some_and(|(old, _)| *old == fp));
            if !cached && to_scan.len() < SENSOR_CHUNKS_PER_TICK {
                to_scan.push((c, fp));
            }
        }
    }
    SENSOR_CACHE.with_borrow_mut(|m| m.retain(|c, _| keep.contains(c)));
    for (c, fp) in to_scan {
        let Some(chunk) = game.world.chunks.get_chunk(c[0], c[1]) else {
            continue;
        };
        let mut found = Vec::new();
        let hits = chunk.blocks_where(|sid| {
            reg.state(sid)
                .is_some_and(|bs| bs.name == SENSOR || bs.name == CALIBRATED)
        });
        for p in hits {
            let sid = horizon_world::registry::BlockStateId(chunk.get(p.x & 15, p.y, p.z & 15));
            let Some(bs) = reg.state(sid) else { continue };
            found.push(([p.x, p.y, p.z], bs.name == CALIBRATED));
        }
        SENSOR_CACHE.with_borrow_mut(|m| {
            m.insert(c, (fp, found));
        });
    }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    // 1) Silent Sneak state update
    let (si_on, visual_pref) = runtime::with(|rt| {
        (rt.registry.is_on(si::ID), rt.registry.bool(si::ID, "visual_crouch"))
    });
    let alive = game.player.as_ref().is_some_and(|p| p.health.health() > 0.0)
        && !matches!(game.screen, Screen::Dead | Screen::Win);
    let moment = si::Moment {
        server: game.remote.is_some(),
        alive,
        riding: game.riding.is_some(),
        spectator: game.spectator(),
    };
    let wants = si::wants_shift(si_on, &moment);
    runtime::with(|rt| {
        let st = &mut rt.modules.silent_sneak;
        if st.drop_ticks > 0 {
            st.drop_ticks -= 1;
        }
        st.sending = wants && st.drop_ticks == 0;
        st.visual_active = si_on && visual_pref && st.sending;
    });

    // 2) Hearing Ranges live listener counts
    let hr_on = runtime::with(|rt| rt.registry.is_on(hr::ID));
    if !hr_on || !game.playing() || game.player.is_none() {
        SENSOR_CACHE.with_borrow_mut(|m| m.clear());
        runtime::with(|rt| {
            rt.modules.hearing_ranges.hearing_sensors = 0;
            rt.modules.hearing_ranges.hearing_wardens = 0;
        });
        return;
    }
    let feet = crate::game::remote::mors_build::feet(game);
    let (sensors, calibrated, wardens, chunk_range) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.bool(hr::ID, "sensors"),
            r.bool(hr::ID, "calibrated"),
            r.bool(hr::ID, "wardens"),
            r.int(hr::ID, "range").clamp(2, 8) as i32,
        )
    });
    let mut sensor_count = 0usize;
    let mut warden_count = 0usize;
    if sensors || calibrated {
        let center = [feet[0] >> 4, feet[2] >> 4];
        update_sensor_cache(game, center, chunk_range);
        SENSOR_CACHE.with_borrow(|m| {
            for (_, list) in m.values() {
                for &(pos, is_cal) in list {
                    if (is_cal && !calibrated) || (!is_cal && !sensors) {
                        continue;
                    }
                    let r = if is_cal { hr::CALIBRATED_RADIUS } else { hr::SENSOR_RADIUS };
                    if hr::heard(pos, feet, r) {
                        sensor_count += 1;
                    }
                }
            }
        });
    } else {
        SENSOR_CACHE.with_borrow_mut(|m| m.clear());
    }
    if wardens {
        for m in &game.mobs {
            if m.removed || !m.alive() || m.kind.id != WARDEN {
                continue;
            }
            let (lo, hi) = (m.bounds().min_position(), m.bounds().max_position());
            let wp = [
                ((lo.x + hi.x) * 0.5).floor() as i32,
                lo.y.floor() as i32,
                ((lo.z + hi.z) * 0.5).floor() as i32,
            ];
            if hr::heard(wp, feet, hr::WARDEN_RADIUS) {
                warden_count += 1;
            }
        }
    }
    runtime::with(|rt| {
        rt.modules.hearing_ranges.hearing_sensors = sensor_count;
        rt.modules.hearing_ranges.hearing_wardens = warden_count;
    });
}

pub(in crate::game) fn outgoing(input: u8) -> u8 {
    let sending = runtime::with(|rt| rt.modules.silent_sneak.sending);
    si::outgoing(input, sending)
}

pub(in crate::game) fn before_use(game: &mut Game<'_>, block: bool) {
    let (on, drop_on_use, cd) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(si::ID), r.bool(si::ID, "drop_on_use"), r.int(si::ID, "use_cooldown").max(1) as u32)
    });
    if !on || !drop_on_use {
        return;
    }
    let sneak_held = game.keys.held(Action::Sneak);
    let hands = game.stack_in(game.selected).is_some() || game.offhand.is_some();
    let Some(r) = game.remote.as_mut() else {
        return;
    };
    if !block {
        runtime::with(|rt| {
            rt.modules.silent_sneak.drop_ticks = rt.modules.silent_sneak.drop_ticks.max(cd);
            rt.modules.silent_sneak.sending = false;
        });
    }
    let Some(flags) = si::before_click(r.last_input, sneak_held, block, hands) else {
        return;
    };
    r.last_input = flags;
    game.send(play::Serverbound::PlayerInput(play::PlayerInput { flags }));
}

pub(in crate::game) fn hearing_shapes(game: &Game<'_>, scene: &mut Scene) {
    let (on, sensors, calibrated, wardens, spheres, chunk_range, sensor_col, warden_col) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(hr::ID),
            r.bool(hr::ID, "sensors"),
            r.bool(hr::ID, "calibrated"),
            r.bool(hr::ID, "wardens"),
            r.bool(hr::ID, "spheres"),
            r.int(hr::ID, "range").clamp(2, 8) as i32,
            r.color(hr::ID, "sensor_color"),
            r.color(hr::ID, "warden_color"),
        )
    });
    if !on || !game.playing() || game.player.is_none() {
        return;
    }
    let feet = crate::game::remote::mors_build::feet(game);
    let player_y = game.player.as_ref().map_or(f64::from(feet[1]), |p| p.position.y) + 0.05;
    let mut emit = |center: [f64; 3], ring_y: f64, radius: f64, color: u32| {
        let seg = hr::segments(radius);
        if spheres {
            for (from, to) in hr::sphere(center, radius, 4, 6, seg) {
                scene.add(Shape::Line { from, to, color, width: 1.5 }, false);
            }
        } else {
            for (from, to) in hr::ring([center[0], ring_y, center[2]], radius, seg) {
                scene.add(Shape::Line { from, to, color, width: 1.8 }, false);
            }
        }
    };

    if sensors || calibrated {
        let mut count = 0usize;
        SENSOR_CACHE.with_borrow(|m| {
            'cached: for (_, list) in m.values() {
                for &(pos, is_cal) in list {
                    if (is_cal && !calibrated) || (!is_cal && !sensors) {
                        continue;
                    }
                    let radius = if is_cal {
                        f64::from(hr::CALIBRATED_RADIUS)
                    } else {
                        f64::from(hr::SENSOR_RADIUS)
                    };
                    let center = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
                    emit(center, player_y, radius, sensor_col);
                    count += 1;
                    if count >= 64 {
                        break 'cached;
                    }
                }
            }
        });
    }

    if wardens {
        for m in &game.mobs {
            if m.removed || !m.alive() || m.kind.id != WARDEN {
                continue;
            }
            let (lo, hi) = (m.bounds().min_position(), m.bounds().max_position());
            let center = [(lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, (lo.z + hi.z) * 0.5];
            emit(center, player_y, f64::from(hr::WARDEN_RADIUS), warden_col);
        }
    }
}

pub(in crate::game) fn hud(game: &Game<'_>, batch: &mut HudBatch, corners: &mut Corners) {
    if !game.playing() || game.player.is_none() {
        return;
    }
    let mut rows: Vec<(String, u32)> = Vec::new();
    runtime::with(|rt| {
        let r = &rt.registry;
        if r.is_on(si::ID) && r.bool(si::ID, "hud_badge") && rt.modules.silent_sneak.sending {
            let vis = if rt.modules.silent_sneak.visual_active { " (crouch visible)" } else { "" };
            rows.push((format!("Silent Sneak{vis}"), 0x38BDF8));
        }
        if r.is_on(hr::ID) && r.bool(hr::ID, "hud") {
            let s = rt.modules.hearing_ranges.hearing_sensors;
            let w = rt.modules.hearing_ranges.hearing_wardens;
            if s > 0 || w > 0 {
                let msg = match (s > 0, w > 0) {
                    (true, true) => format!("Heard by: {s} sensor(s), {w} warden(s)"),
                    (true, false) => format!("Heard by: {s} sculk sensor(s)"),
                    (false, true) => format!("Heard by: {w} warden(s)!"),
                    _ => unreachable!(),
                };
                rows.push((msg, if w > 0 { 0xFF5555 } else { 0x2DD4BF }));
            }
        }
    });
    if rows.is_empty() {
        return;
    }
    let w = rows.iter().map(|(t, _)| game.native_text_width(batch, t)).fold(0.0, f32::max) + 8.0;
    let h = rows.len() as f32 * 10.0 + 4.0;
    let (x, y) = corners.place(Corner::TopLeft, w, h);
    game.native_fill(batch, [x, y, w, h], 0x8000_0000);
    for (i, (text, rgb)) in rows.iter().enumerate() {
        game.native_text(batch, text, [x + 4.0, y + 3.0 + i as f32 * 10.0], 0xFF00_0000 | rgb, false);
    }
}
