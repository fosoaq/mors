// Highway Builder, the game side. Added as `game::remote::mors_road`. The road and what each
// slice needs are the core's; here the cells are read, a tool or a road block taken, one block
// dug or a few placed a tick, and the walk goes on while the road ahead is done.
use crate::game::Game;
use crate::game::remote::{mors_build as build, mors_dig as dig};
use ::mors::core::modules::highway_builder::{self as hb, Found, Task};
use ::mors::core::registry::NoticeKind;
use ::mors::core::runtime;

/// How far ahead of the walker's slice the road is worked.
const AHEAD: i32 = 3;
/// Ticks with work that can't be done before giving up.
const STUCK: u32 = 100;

fn found(game: &Game<'_>, c: hb::Cell, list: &[String]) -> Found {
    let state = game.world.block(c[0], c[1], c[2]);
    let facts = game.res.facts();
    if facts.is_air(state) {
        return Found::Empty;
    }
    let Some(block) = game.pack.assets.registry.state(state) else { return Found::Empty };
    if block.name.ends_with("water") || block.name.ends_with("lava") || block.name.ends_with("bubble_column") {
        Found::Liquid
    } else if facts.get(state).replaceable {
        Found::Empty
    } else {
        Found::Block { listed: build::listed(list, &block.name) }
    }
}

fn stop(why: String) {
    runtime::with(|rt| {
        rt.registry
            .notify(NoticeKind::Warn, ::mors::core::lang::trf("Highway Builder stopped: {why}.", &[("why", &why)]));
        if let Some(i) = rt.registry.index(hb::ID) {
            rt.registry.set_on(i, false);
        }
        rt.modules.highway = Default::default();
    });
}

/// The hotbar's fastest tool for the block, leaving those with `spare` uses or fewer alone; a
/// slot that doesn't wear if every faster one is that worn.
fn take_tool(game: &mut Game<'_>, pos: hb::Cell, spare: u32) {
    let state = game.world.block(pos[0], pos[1], pos[2]);
    let Some(name) = game.pack.assets.registry.state(state).map(|s| s.name.clone()) else { return };
    // (speed, whether it is held already, slot)
    let best = (0..9)
        .filter_map(|slot| {
            let stack = game.stack_in(slot);
            let spared = stack.is_none_or(|s| {
                let max = horizon_items::durability::stack_max_damage(game.items(), s);
                max == 0 || max.saturating_sub(s.damage) > spare
            });
            spared.then(|| (game.items().mining_speed(stack, &name), slot == game.selected, slot))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    if let Some((_, _, slot)) = best {
        game.selected = slot;
    }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let on = runtime::with(|rt| rt.registry.is_on(hb::ID) && !rt.registry.panicked());
    if !on || game.player.is_none() || game.remote.is_none() {
        runtime::with(|rt| {
            if rt.modules.highway.road.is_some() {
                rt.modules.highway = Default::default();
            }
        });
        return;
    }
    // Eating, a screen: wait.
    if !crate::game::remote::mors_combat::in_world(game, false) || game.using.is_some() || game.station.is_some() {
        runtime::with(|rt| rt.modules.highway.walk = false);
        return;
    }
    let feet = build::feet(game);
    let yaw = game.yaw;
    let (road, list, per_tick, spare, mut digging, stuck) = runtime::with(|rt| {
        let r = &rt.registry;
        let s = &mut rt.modules.highway;
        let road = *s.road.get_or_insert_with(|| hb::Road {
            origin: feet,
            ahead: ::mors::core::modules::auto_build::facing(yaw),
            width: r.int(hb::ID, "width") as i32,
            height: r.int(hb::ID, "height") as i32,
            replace: r.choice(hb::ID, "floor") == "replace",
            railings: r.bool(hb::ID, "railings"),
            above_rails: r.bool(hb::ID, "above_rails"),
            liquids: r.bool(hb::ID, "liquids"),
        });
        (
            road,
            r.list(hb::ID, "blocks").to_vec(),
            r.int(hb::ID, "per_tick") as usize,
            r.int(hb::ID, "spare") as u32,
            s.digging,
            s.stuck,
        )
    });
    let [slice, lane, up] = road.place_of(feet);
    if lane.abs() > 1 || !(-1..=1).contains(&up) {
        return stop(::mors::core::lang::trf(
            "you left the road after {blocks}",
            &[("blocks", &::mors::core::lang::trn(slice.max(0) as usize, "{n} block", "{n} blocks"))],
        ));
    }
    // The nearest slice with work, from the one just passed.
    let work = (slice - 1..=slice + AHEAD).find_map(|k| {
        let tasks = road.tasks(k, &mut |c| found(game, c, &list));
        (!tasks.is_empty()).then_some((k, tasks))
    });
    // On only while this slice and the next are done (and the walker stands on the road).
    let walk = up == 0 && work.as_ref().is_none_or(|w| w.0 > slice + 1);
    if walk {
        let to = road.at(slice + AHEAD, 0, 0);
        if let Some(p) = game.player.as_ref() {
            let (dx, dz) = (f64::from(to[0]) + 0.5 - p.position.x, f64::from(to[2]) + 0.5 - p.position.z);
            let want = (-dx.atan2(dz)).to_degrees() as f32;
            game.yaw = ::mors::core::modules::kill_aura::unwrap_yaw(game.yaw, want);
        }
    }
    let mut stuck = if walk || digging.is_some() { 0 } else { stuck };
    if let Some((_, tasks)) = work {
        match tasks[0] {
            Task::Dig(pos) => {
                take_tool(game, pos, spare);
                match dig::work(game, pos, &mut digging) {
                    None => {
                        return stop(::mors::core::lang::trf(
                            "the block at {x} {y} {z} can't be dug",
                            &[("x", &pos[0].to_string()), ("y", &pos[1].to_string()), ("z", &pos[2].to_string())],
                        ));
                    }
                    Some(true) => stuck = 0,
                    Some(false) => {}
                }
            }
            Task::Place(_) => {
                let fits = |item: &str| build::listed(&list, item) && build::full_block(game, item);
                let Some(block) = build::block_slot(game, fits) else {
                    return stop(::mors::core::lang::trf(
                        "out of road blocks after {blocks}",
                        &[("blocks", &::mors::core::lang::trn(slice.max(0) as usize, "{n} block", "{n} blocks"))],
                    ));
                };
                game.selected = block;
                let mut placed = 0;
                // Those behind the first digging task wait their turn.
                for task in tasks.iter().take_while(|t| matches!(t, Task::Place(_))) {
                    let Task::Place(pos) = *task else { break };
                    if placed < per_tick && build::place(game, pos, false, true, false) {
                        placed += 1;
                    }
                }
                if placed > 0 {
                    stuck = 0;
                } else if !walk {
                    stuck += 1;
                }
            }
        }
    }
    if stuck > STUCK {
        return stop(::mors::core::lang::tr("a block can't be placed (nothing to place it against?)").into_owned());
    }
    runtime::with(|rt| {
        let s = &mut rt.modules.highway;
        (s.walk, s.digging, s.stuck) = (walk, digging, stuck);
    });
}
