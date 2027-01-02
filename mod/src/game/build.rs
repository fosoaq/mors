// Block placing modules, the game side: Scaffold, Surround, Hole Filler, Auto Trap, Air Place.
// Added as `game::remote::mors_build`, inside the server client's module. A block goes out as the
// game's own `UseItemOn`: against a solid neighbour's face when there is one (as a player
// clicks), or on the spot itself (air place: the server places into a replaceable block).
use crate::game::Game;
use ::mors::core::modules::{
    air_place as ap, auto_trap as at, auto_web as aw, burrow as bu, hole_filler as hf, liquid_filler as lf,
    nuker as nk, scaffold as sc, self_trap as st, self_web as sw, spawn_proofer as sp, surround as su,
};
use ::mors::core::runtime;
use horizon_client::actions::Action;
use horizon_protocol::packets::Empty;
use horizon_protocol::packets::play::{self, Serverbound as S};

const PLAYER: &str = "minecraft:player";
/// Ticks a block asked for waits for the server before it is asked for again.
const PENDING: u32 = 6;

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    ghosts(game);
    runtime::with(|rt| {
        rt.modules.placing.retain_mut(|(_, t)| {
            *t = t.saturating_sub(1);
            *t > 0
        })
    });
    if game.player.is_none() || game.remote.is_none() || !game.playing() || game.spectator() {
        return;
    }
    scaffold(game);
    surround(game);
    trap(game);
    holes(game);
    air_place(game);
    self_trap(game);
    web(game);
    liquids(game);
    self_web(game);
    spawn_proof(game);
    anvils(game);
    anti_anvil(game);
    anti_bed(game);
    bed_defender(game);
    auto_build(game);
    burrow(game);
}

/// Ghost Block: a use with a block in hand or a left click on a ghost, kept from the server and
/// done on this client alone (next tick, with the world at hand).
pub(in crate::game) fn ghost_outgoing(game: &Game<'_>, packet: &S) -> bool {
    use ::mors::core::modules::ghost_block as gb;
    let Some((sneak_real, remove)) = runtime::with(|rt| {
        (rt.registry.is_on(gb::ID) && !rt.registry.panicked())
            .then(|| (rt.registry.bool(gb::ID, "sneak_real"), rt.registry.bool(gb::ID, "break")))
    }) else {
        return false;
    };
    match packet {
        S::UseItemOn(u) => {
            if sneak_real && game.keys.held(Action::Sneak) {
                return false;
            }
            let stack = if u.hand == 1 { game.offhand.as_ref() } else { game.held() };
            let Some(placed) = stack.and_then(|s| game.pack.assets.registry.default_state(&s.item)) else {
                return false;
            };
            if game.res.facts().is_air(placed) {
                return false;
            }
            let d = DIRS[(u.face as usize).min(5)];
            let on_ghost = runtime::with(|rt| rt.modules.ghost_block.ghosts.iter().any(|g| g.0 == u.pos));
            let at = if open(game, u.pos) { u.pos } else { [u.pos[0] + d[0], u.pos[1] + d[1], u.pos[2] + d[2]] };
            if !open(game, at) {
                // A click on a ghost never reaches the server (it would build on air there).
                return on_ghost;
            }
            // What is there now: the client puts its own guess of the block in after the send.
            let was = state(game, at).0;
            runtime::with(|rt| rt.modules.ghost_block.pending.push((at, Some((placed.0, was)))));
            true
        }
        S::PlayerAction(a) if remove && a.action == 0 => {
            let ghost = runtime::with(|rt| rt.modules.ghost_block.ghosts.iter().any(|g| g.0 == a.pos));
            if ghost {
                runtime::with(|rt| rt.modules.ghost_block.pending.push((a.pos, None)));
            }
            ghost
        }
        _ => false,
    }
}

/// Ghost Block's writes, and every ghost undone when it is turned off (if it clears).
fn ghosts(game: &mut Game<'_>) {
    use ::mors::core::modules::ghost_block as gb;
    let (on, clear, pending) = runtime::with(|rt| {
        (
            rt.registry.is_on(gb::ID),
            rt.registry.bool(gb::ID, "clear"),
            std::mem::take(&mut rt.modules.ghost_block.pending),
        )
    });
    let mut st = runtime::with(|rt| std::mem::take(&mut rt.modules.ghost_block.ghosts));
    let mut writes: Vec<([i32; 3], horizon_world::registry::BlockStateId)> = Vec::new();
    for (p, s) in pending {
        match s {
            Some((s, was)) => {
                if !st.iter().any(|g| g.0 == p) {
                    st.push((p, was));
                }
                writes.push((p, horizon_world::registry::BlockStateId(s)));
            }
            None => {
                if let Some(i) = st.iter().position(|g| g.0 == p) {
                    let (_, was) = st.remove(i);
                    writes.push((p, horizon_world::registry::BlockStateId(was)));
                }
            }
        }
    }
    if !on && clear {
        writes.extend(st.drain(..).map(|(p, was)| (p, horizon_world::registry::BlockStateId(was))));
    } else if !on {
        st.clear();
    }
    for (p, s) in writes {
        game.with_player_block_edit(|g| {
            let _ = g.world.set(p[0], p[1], p[2], s);
        });
    }
    runtime::with(|rt| rt.modules.ghost_block.ghosts = st);
}

/// Anti Anvil: a falling anvil over the player's column: a block two over the feet.
fn anti_anvil(game: &mut Game<'_>) {
    use ::mors::core::modules::anti_anvil as aa;
    let (on, list) = runtime::with(|rt| {
        (rt.registry.is_on(aa::ID) && !rt.registry.panicked(), rt.registry.list(aa::ID, "blocks").to_vec())
    });
    if !on {
        return;
    }
    let f = feet(game);
    let falling = game.falling.iter().any(|b| {
        let (x, y, z) = (b.position.x.floor() as i32, b.position.y.floor() as i32, b.position.z.floor() as i32);
        x == f[0]
            && z == f[2]
            && y > f[1] + 1
            && y < f[1] + 16
            && game.pack.assets.registry.state(b.state).is_some_and(|s| s.name.ends_with("anvil"))
    });
    if falling {
        build(game, &[[f[0], f[1] + 2, f[2]]], &list, 1, true, true);
    }
}

/// Anti Bed: string in the player's own cells, a bed at the head dug out.
fn anti_bed(game: &mut Game<'_>) {
    use ::mors::core::modules::anti_bed as ab;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ab::ID) && !r.panicked()).then(|| {
            (
                [r.bool(ab::ID, "bottom"), r.bool(ab::ID, "middle"), r.bool(ab::ID, "top")],
                r.bool(ab::ID, "only_in_hole"),
                r.bool(ab::ID, "break"),
                rt.modules.anti_bed,
            )
        })
    });
    let Some((cells, hole, dig, mut st)) = o else {
        runtime::with(|rt| rt.modules.anti_bed = Default::default());
        return;
    };
    let f = feet(game);
    let walled = [[0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
        .iter()
        .all(|d| solid(game, [f[0] + d[0], f[1] + d[1], f[2] + d[2]]));
    if hole && !walled {
        return;
    }
    let head = [f[0], f[1] + 1, f[2]];
    let bed = game.pack.assets.registry.state(state(game, head)).is_some_and(|s| s.name.ends_with("_bed"));
    match st.digging {
        Some((p, n)) if p == head && bed => {
            if n + 1 >= ab::DIG_TICKS {
                crate::game::remote::mors_dig::dig_step(game, p, true);
                st.digging = None;
            } else {
                st.digging = Some((p, n + 1));
            }
        }
        _ if dig && bed => {
            crate::game::remote::mors_dig::dig_step(game, head, false);
            st.digging = Some((head, 0));
        }
        _ => st.digging = None,
    }
    runtime::with(|rt| rt.modules.anti_bed = st);
    let spots: Vec<[i32; 3]> =
        (0..3).filter(|&i| cells[i]).map(|i| [f[0], f[1] + i as i32, f[2]]).filter(|&p| open(game, p)).collect();
    build(game, &spots, &["string".to_string()], 3, true, true);
}

/// Auto Build: the cells fixed where it was turned on, built a few a tick; a portal lit after.
fn auto_build(game: &mut Game<'_>) {
    use ::mors::core::modules::auto_build as ab;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ab::ID) && !r.panicked()).then(|| {
            (
                r.choice(ab::ID, "mode") == "portal",
                r.bool(ab::ID, "light"),
                r.int(ab::ID, "size") as i32,
                r.list(ab::ID, "blocks").to_vec(),
                r.int(ab::ID, "per_tick") as usize,
            )
        })
    });
    let Some((portal, light, size, list, per_tick)) = o else {
        runtime::with(|rt| rt.modules.auto_build = None);
        return;
    };
    let plan = runtime::with(|rt| rt.modules.auto_build.clone());
    let (cells, light_at) = match plan {
        Some(p) => p,
        None => {
            let f = feet(game);
            let p = if portal {
                let (cells, at) = ab::portal(f, ab::facing(game.yaw));
                (cells, light.then_some(at))
            } else {
                (ab::platform(f, size), None)
            };
            runtime::with(|rt| rt.modules.auto_build = Some(p.clone()));
            p
        }
    };
    let blocks: Vec<String> = if portal { vec!["obsidian".to_string()] } else { list };
    let open_cells: Vec<[i32; 3]> = cells.iter().copied().filter(|&c| open(game, c)).collect();
    if !open_cells.is_empty() {
        if build(game, &open_cells, &blocks, per_tick, true, true) == 0
            && block_slot(game, |i| listed(&blocks, i)).is_none()
        {
            runtime::with(|rt| {
                rt.registry.notify(
                    ::mors::core::NoticeKind::Bad,
                    ::mors::core::lang::tr("Auto Build: no blocks to build with").into_owned(),
                )
            });
            turn_off(ab::ID);
        }
        return;
    }
    // Built: light the portal from the inside of its bottom.
    if let Some(at) = light_at
        && let Some(slot) = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == "minecraft:flint_and_steel"))
    {
        let before = game.selected;
        game.selected = slot;
        game.remote_send_carried();
        let seq = game.next_sequence();
        game.send(S::UseItemOn(play::UseItemOn {
            hand: 0,
            pos: at,
            face: 1,
            cursor: [0.5, 1.0, 0.5],
            inside: false,
            world_border: false,
            sequence: seq,
        }));
        game.swing_arm();
        game.send(S::Punch(Empty));
        game.selected = before;
        game.remote_send_carried();
    }
    turn_off(ab::ID);
}

/// Bed Defender: the nearest bed within reach walled in.
fn bed_defender(game: &mut Game<'_>) {
    use ::mors::core::modules::bed_defender as bd;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(bd::ID) && !r.panicked()).then(|| {
            (
                r.int(bd::ID, "layers") as i32,
                r.bool(bd::ID, "sides_first"),
                r.bool(bd::ID, "under"),
                r.bool(bd::ID, "sneak"),
                r.int(bd::ID, "per_tick") as usize,
                r.list(bd::ID, "blocks").to_vec(),
            )
        })
    });
    let Some((layers, sides_first, under, sneak, per_tick, list)) = o else { return };
    if sneak && !game.keys.held(Action::Sneak) {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let is_bed = |game: &Game<'_>, p: [i32; 3]| {
        game.pack.assets.registry.state(state(game, p)).is_some_and(|s| s.name.ends_with("_bed"))
    };
    let f = feet(game);
    let mut bed = None;
    'find: for x in f[0] - 5..=f[0] + 5 {
        for y in f[1] - 3..=f[1] + 3 {
            for z in f[2] - 5..=f[2] + 5 {
                let p = [x, y, z];
                if is_bed(game, p)
                    && nk::distance(eye, p) <= 5.0
                    && bed.is_none_or(|b| nk::distance(eye, p) < nk::distance(eye, b))
                {
                    bed = Some(p);
                    if nk::distance(eye, p) < 1.5 {
                        break 'find;
                    }
                }
            }
        }
    }
    let Some(b) = bed else { return };
    let Some(other) = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
        .iter()
        .map(|d| [b[0] + d[0], b[1], b[2] + d[2]])
        .find(|&p| is_bed(game, p))
    else {
        return;
    };
    let head = [f[0], f[1] + 1, f[2]];
    let spots: Vec<[i32; 3]> = bd::shell([b, other], layers, sides_first, under)
        .into_iter()
        .filter(|&p| p != f && p != head && open(game, p))
        .collect();
    build(game, &spots, &list, per_tick, true, true);
}

/// Self Anvil: an anvil two blocks over the head, then off. Auto Anvil: one over the nearest
/// enemy's head every `delay` ticks.
fn anvils(game: &mut Game<'_>) {
    use ::mors::core::modules::self_anvil as sa;
    let list: Vec<String> = sa::ANVILS.iter().map(|s| s.to_string()).collect();
    let (own, auto) = runtime::with(|rt| (rt.registry.is_on(sa::ID), rt.registry.is_on(sa::AUTO)));
    if own {
        let f = feet(game);
        if build(game, &[[f[0], f[1] + 2, f[2]]], &list, 1, true, true) > 0 || !open(game, [f[0], f[1] + 2, f[2]]) {
            turn_off(sa::ID);
        }
    }
    if !auto {
        return;
    }
    let (range, height, delay, friends, wait) = runtime::with(|rt| {
        let r = &rt.registry;
        rt.modules.anvil_wait = rt.modules.anvil_wait.saturating_sub(1);
        (
            r.float(sa::AUTO, "range"),
            r.int(sa::AUTO, "height") as i32,
            r.int(sa::AUTO, "delay") as u32,
            r.bool(sa::AUTO, "friends"),
            rt.modules.anvil_wait,
        )
    });
    if wait > 0 {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let target = players(game, friends)
        .into_iter()
        .map(|(f, _)| [f[0], f[1] + 1 + height, f[2]])
        .filter(|&p| nk::distance(eye, p) <= range && open(game, p))
        .min_by(|a, b| nk::distance(eye, *a).total_cmp(&nk::distance(eye, *b)));
    let Some(spot) = target else { return };
    if build(game, &[spot], &list, 1, true, true) > 0 {
        runtime::with(|rt| rt.modules.anvil_wait = delay);
    }
}

fn state(game: &Game<'_>, p: [i32; 3]) -> horizon_world::registry::BlockStateId {
    game.world.block(p[0], p[1], p[2])
}

/// A block a new one may go into (air, grass, fluids...).
pub(in crate::game) fn open(game: &Game<'_>, p: [i32; 3]) -> bool {
    let s = state(game, p);
    game.res.facts().is_air(s) || game.res.facts().get(s).replaceable
}

fn solid(game: &Game<'_>, p: [i32; 3]) -> bool {
    !open(game, p)
}

pub(in crate::game) fn listed(list: &[String], item: &str) -> bool {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    list.iter().any(|l| {
        let l = l.trim();
        l == item || l.strip_prefix("minecraft:").unwrap_or(l) == short
    })
}

/// A full solid block's item (what Scaffold builds with).
pub(in crate::game) fn full_block(game: &Game<'_>, item: &str) -> bool {
    let Some(s) = game.pack.assets.registry.default_state(item) else { return false };
    let f = game.res.facts().get(s);
    f.full_collision
        && !matches!(item, "minecraft:sand" | "minecraft:red_sand" | "minecraft:gravel" | "minecraft:tnt")
        && !item.ends_with("_shulker_box")
        && !item.ends_with("concrete_powder")
}

/// The hotbar slot to build with: the held one if it fits, else the first that does.
pub(in crate::game) fn block_slot(game: &Game<'_>, fits: impl Fn(&str) -> bool) -> Option<usize> {
    let ok = |i: usize| game.stack_in(i).is_some_and(|s| fits(&s.item));
    if ok(game.selected) {
        return Some(game.selected);
    }
    (0..9).find(|&i| ok(i))
}

fn pending(p: [i32; 3]) -> bool {
    runtime::with(|rt| rt.modules.placing.iter().any(|(q, _)| *q == p))
}

/// A block a click uses instead of building on (a bed would be slept in, a chest opened).
fn uses_click(game: &Game<'_>, p: [i32; 3]) -> bool {
    game.pack.assets.registry.state(state(game, p)).is_some_and(|s| {
        let n = s.name.strip_prefix("minecraft:").unwrap_or(&s.name);
        n.ends_with("_bed")
            || n.ends_with("chest")
            || n.ends_with("shulker_box")
            || n.ends_with("door")
            || n.ends_with("_button")
            || n.ends_with("fence_gate")
            || n.ends_with("anvil")
            || matches!(
                n,
                "barrel"
                    | "crafting_table"
                    | "furnace"
                    | "smoker"
                    | "blast_furnace"
                    | "lever"
                    | "brewing_stand"
                    | "enchanting_table"
                    | "respawn_anchor"
                    | "hopper"
                    | "dispenser"
                    | "dropper"
            )
    })
}

/// The direction ids of the protocol: down, up, north, south, west, east.
const DIRS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// Places the held block at `p`: against a neighbour's face, or into `p` itself with `air`.
/// Whether a packet went out.
pub(in crate::game) fn place(game: &mut Game<'_>, p: [i32; 3], air: bool, swing: bool, rotate: bool) -> bool {
    if !open(game, p) || pending(p) {
        return false;
    }
    let Some(eye) = game.eye_position() else { return false };
    if nk::distance(eye, p) > 5.5 {
        return false;
    }
    // The neighbour to click and its face toward `p` (the face's id is the opposite direction's).
    let against = (0..6).find_map(|d| {
        let n = [p[0] + DIRS[d][0], p[1] + DIRS[d][1], p[2] + DIRS[d][2]];
        (solid(game, n) && !uses_click(game, n)).then_some((n, (d ^ 1) as i32))
    });
    let (pos, face) = match against {
        Some(a) => a,
        None if air => (p, 1),
        None => return false,
    };
    let d = DIRS[face as usize];
    let cursor = [0.5 + 0.5 * d[0] as f32, 0.5 + 0.5 * d[1] as f32, 0.5 + 0.5 * d[2] as f32];
    if rotate {
        let hit = [
            f64::from(pos[0]) + f64::from(cursor[0]),
            f64::from(pos[1]) + f64::from(cursor[1]),
            f64::from(pos[2]) + f64::from(cursor[2]),
        ];
        let v = [hit[0] - eye[0], hit[1] - eye[1], hit[2] - eye[2]];
        let yaw = (-v[0].atan2(v[2])).to_degrees() as f32;
        let pitch = (-v[1].atan2((v[0] * v[0] + v[2] * v[2]).sqrt())).to_degrees() as f32;
        let on_ground = game.player.as_ref().is_some_and(|p| p.ground.on_ground);
        game.send(S::MovePlayerRot(play::MovePlayerRot { yaw, pitch, flags: u8::from(on_ground) }));
    }
    game.remote_send_carried();
    let seq = game.next_sequence();
    game.send(S::UseItemOn(play::UseItemOn {
        hand: 0,
        pos,
        face,
        cursor,
        inside: false,
        world_border: false,
        sequence: seq,
    }));
    if swing {
        game.swing_arm();
        game.send(S::Punch(Empty));
    }
    runtime::with(|rt| rt.modules.placing.push((p, PENDING)));
    true
}

/// Takes the slot for building, remembering the one held before.
fn take(game: &mut Game<'_>, slot: usize, from: &mut Option<usize>) {
    if game.selected != slot {
        from.get_or_insert(game.selected);
        game.selected = slot;
    }
}

pub(in crate::game) fn feet(game: &Game<'_>) -> [i32; 3] {
    let p = game.player.as_ref().map(|p| p.position).unwrap_or_default();
    [p.x.floor() as i32, (p.y + 0.2).floor() as i32, p.z.floor() as i32]
}

fn scaffold(game: &mut Game<'_>) {
    let (on, list, blocks, extend, tower, keep_y, down, air, rotate, swing, back) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(sc::ID),
            r.choice(sc::ID, "list"),
            r.list(sc::ID, "blocks").to_vec(),
            r.int(sc::ID, "extend") as i32,
            r.bool(sc::ID, "tower"),
            r.bool(sc::ID, "keep_y"),
            r.bool(sc::ID, "down"),
            r.bool(sc::ID, "air_place"),
            r.bool(sc::ID, "rotate"),
            r.bool(sc::ID, "swing"),
            r.bool(sc::ID, "switch_back"),
        )
    });
    if !on {
        let (from, _) = runtime::with(|rt| (rt.modules.scaffold.switched_from.take(), rt.modules.scaffold.y.take()));
        if let Some(slot) = from.filter(|_| back) {
            game.selected = slot;
        }
        return;
    }
    let f = feet(game);
    let (vx, vz, grounded) =
        game.player.as_ref().map_or((0.0, 0.0, false), |p| (p.velocity.x, p.velocity.z, p.ground.on_ground));
    let jumping = game.keys.held(Action::Jump);
    let sneaking = game.keys.held(Action::Sneak);
    let mut y = f[1] - 1;
    if keep_y && !(tower && jumping) {
        let kept = runtime::with(|rt| *rt.modules.scaffold.y.get_or_insert(y));
        y = kept.min(y);
    } else {
        runtime::with(|rt| rt.modules.scaffold.y = Some(y));
    }
    if down && sneaking && grounded {
        y -= 1;
    }
    let fits = |item: &str| full_block(game, item) && nk::listed(list, &blocks, item);
    let Some(slot) = block_slot(game, fits) else { return };
    let mut from = runtime::with(|rt| rt.modules.scaffold.switched_from);
    // The server refuses a block inside the player as it last saw them: both this tick's feet and
    // last tick's must be clear of it.
    let now_y = game.player.as_ref().map_or(0.0, |p| p.position.y);
    let last_y = runtime::with(|rt| std::mem::replace(&mut rt.modules.scaffold.last_y, now_y));
    for p in sc::targets(f, y, sc::direction(vx, vz), extend) {
        if !open(game, p) || now_y.min(last_y) < f64::from(p[1] + 1) - 1e-3 {
            continue;
        }
        take(game, slot, &mut from);
        place(game, p, air, swing, rotate);
    }
    runtime::with(|rt| rt.modules.scaffold.switched_from = from);
}

/// Builds `spots` (in order) from the first hotbar slot holding a listed block, up to `per_tick`.
fn build(game: &mut Game<'_>, spots: &[[i32; 3]], list: &[String], per_tick: usize, air: bool, swing: bool) -> usize {
    let Some(slot) = block_slot(game, |i| listed(list, i)) else { return 0 };
    let before = game.selected;
    let mut placed = 0;
    for &p in spots {
        if placed >= per_tick {
            break;
        }
        if !open(game, p) || pending(p) {
            continue;
        }
        game.selected = slot;
        if place(game, p, air, swing, false) {
            placed += 1;
        }
    }
    // Back to the hand held before, at once (the server got the slot with each block).
    if game.selected != before {
        game.selected = before;
        game.remote_send_carried();
    }
    placed
}

fn turn_off(id: &str) {
    runtime::with(|rt| {
        if let Some(i) = rt.registry.index(id) {
            rt.registry.set_on(i, false);
        }
    });
}

fn surround(game: &mut Game<'_>) {
    let (on, list, per_tick, below, double, only_ground, toggle_y, toggle_done, air, swing) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(su::ID),
            r.list(su::ID, "blocks").to_vec(),
            r.int(su::ID, "per_tick") as usize,
            r.bool(su::ID, "below"),
            r.bool(su::ID, "double"),
            r.bool(su::ID, "only_ground"),
            r.bool(su::ID, "toggle_y"),
            r.bool(su::ID, "toggle_done"),
            r.bool(su::ID, "air_place"),
            r.bool(su::ID, "swing"),
        )
    });
    if !on {
        runtime::with(|rt| rt.modules.surround.y = None);
        return;
    }
    let f = feet(game);
    let started = runtime::with(|rt| *rt.modules.surround.y.get_or_insert(f[1]));
    if toggle_y && started != f[1] {
        turn_off(su::ID);
        return;
    }
    if only_ground && !game.player.as_ref().is_some_and(|p| p.ground.on_ground) {
        return;
    }
    let ring = su::ring(f, below, double);
    build(game, &ring, &list, per_tick, air, swing);
    if toggle_done && ring.iter().all(|&p| solid(game, p)) {
        turn_off(su::ID);
    }
}

/// The other players near: their feet's block and their distance from the eye.
fn players(game: &Game<'_>, skip_friends: bool) -> Vec<([i32; 3], [f64; 3])> {
    let me = game.player.as_ref().map(|p| p.entity_id as i64);
    game.mobs
        .iter()
        .filter(|m| !m.removed && m.alive() && m.kind.id == PLAYER && Some(m.id as i64) != me)
        .filter(|m| !crate::game::mors_world::not_target(game, m.id))
        .filter(|m| {
            !skip_friends || {
                let name = game.remote_player_name(m.id).map(str::to_owned);
                let uuid = game.remote_player_uuid(m.id).map(|u| format!("{u:032x}"));
                !name.is_some_and(|n| runtime::with(|rt| rt.registry.is_friend(&n, uuid.as_deref())))
            }
        })
        .map(|m| {
            let p = m.position;
            ([p.x.floor() as i32, (p.y + 0.2).floor() as i32, p.z.floor() as i32], [p.x, p.y, p.z])
        })
        .collect()
}

fn trap(game: &mut Game<'_>) {
    let (on, list, range, top, bottom, per_tick, delay, friends, swing) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(at::ID),
            r.list(at::ID, "blocks").to_vec(),
            r.float(at::ID, "range"),
            r.choice(at::ID, "top"),
            r.choice(at::ID, "bottom"),
            r.int(at::ID, "per_tick") as usize,
            r.int(at::ID, "delay") as u32,
            r.bool(at::ID, "friends"),
            r.bool(at::ID, "swing"),
        )
    });
    if !on
        || runtime::with(|rt| {
            let w = &mut rt.modules.auto_trap.wait;
            *w = w.saturating_sub(1);
            *w > 0
        })
    {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let target = players(game, friends)
        .into_iter()
        .map(|(f, p)| (f, ((p[0] - eye[0]).powi(2) + (p[1] - eye[1]).powi(2) + (p[2] - eye[2]).powi(2)).sqrt()))
        .filter(|(_, d)| *d <= range + 1.0)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((f, _)) = target else { return };
    let spots: Vec<[i32; 3]> =
        at::shape(f, top, bottom).into_iter().filter(|&p| nk::distance(eye, p) <= range).collect();
    if build(game, &spots, &list, per_tick, true, swing) > 0 {
        runtime::with(|rt| rt.modules.auto_trap.wait = delay);
    }
}

fn holes(game: &mut Game<'_>) {
    let (on, list, range, near, near_range, own, delay, per_tick, swing) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(hf::ID),
            r.list(hf::ID, "blocks").to_vec(),
            r.float(hf::ID, "range"),
            r.bool(hf::ID, "near_targets"),
            r.float(hf::ID, "target_range"),
            r.bool(hf::ID, "own"),
            r.int(hf::ID, "delay") as u32,
            r.int(hf::ID, "per_tick") as usize,
            r.bool(hf::ID, "swing"),
        )
    });
    if !on
        || runtime::with(|rt| {
            let w = &mut rt.modules.hole_filler.wait;
            *w = w.saturating_sub(1);
            *w > 0
        })
    {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let me = feet(game);
    let others = if near { players(game, true) } else { Vec::new() };
    if near && others.is_empty() {
        return;
    }
    let area = nk::Area { cube: false, range, up: 2, down: 3, flatten: false };
    let spots: Vec<[i32; 3]> = nk::around(&area, me, eye)
        .into_iter()
        .map(|(p, _)| p)
        .filter(|&p| !(own && (p[0] - me[0]).abs() <= 1 && (p[2] - me[2]).abs() <= 1 && (p[1] - me[1]).abs() <= 1))
        .filter(|&p| {
            !near
                || others.iter().any(|(_, o)| {
                    let c = [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5];
                    ((c[0] - o[0]).powi(2) + (c[1] - o[1]).powi(2) + (c[2] - o[2]).powi(2)).sqrt() <= near_range
                })
        })
        .filter(|&p| hf::hole(|q| open(game, q), |q| solid(game, q), p))
        .collect();
    if build(game, &spots, &list, per_tick, true, swing) > 0 {
        runtime::with(|rt| rt.modules.hole_filler.wait = delay);
    }
}

fn air_place(game: &mut Game<'_>) {
    let (on, range, delay) = runtime::with(|rt| {
        let r = &rt.registry;
        let w = &mut rt.modules.air_place_wait;
        *w = w.saturating_sub(1);
        (r.is_on(ap::ID) && *w == 0, r.float(ap::ID, "range"), r.int(ap::ID, "delay") as u32)
    });
    if !on || !game.right || game.pick().is_some() || game.crosshair_entity(true).is_some() {
        return;
    }
    if !game.held().is_some_and(|s| game.pack.assets.registry.default_state(&s.item).is_some()) {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let spot = ap::spot(eye, game.yaw, game.pitch, range);
    if place(game, spot, true, true, false) {
        runtime::with(|rt| rt.modules.air_place_wait = delay);
    }
}

fn self_trap(game: &mut Game<'_>) {
    let (on, list, top, bottom, per_tick, done, swing) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(st::ID),
            r.list(st::ID, "blocks").to_vec(),
            r.choice(st::ID, "top"),
            r.choice(st::ID, "bottom"),
            r.int(st::ID, "per_tick") as usize,
            r.bool(st::ID, "toggle_done"),
            r.bool(st::ID, "swing"),
        )
    });
    if !on {
        return;
    }
    let shape = at::shape(feet(game), top, bottom);
    build(game, &shape, &list, per_tick, true, swing);
    if done && shape.iter().all(|&p| solid(game, p)) {
        turn_off(st::ID);
    }
}

fn web(game: &mut Game<'_>) {
    let (on, range, doubles, friends, delay) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(aw::ID),
            r.float(aw::ID, "range"),
            r.bool(aw::ID, "doubles"),
            r.bool(aw::ID, "friends"),
            r.int(aw::ID, "delay") as u32,
        )
    });
    if !on
        || runtime::with(|rt| {
            let w = &mut rt.modules.auto_web.wait;
            *w = w.saturating_sub(1);
            *w > 0
        })
    {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let Some((f, _)) = players(game, friends)
        .into_iter()
        .map(|(f, p)| (f, ((p[0] - eye[0]).powi(2) + (p[1] - eye[1]).powi(2) + (p[2] - eye[2]).powi(2)).sqrt()))
        .filter(|(_, d)| *d <= range)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    else {
        return;
    };
    let mut spots = vec![f];
    if doubles {
        spots.push([f[0], f[1] + 1, f[2]]);
    }
    if build(game, &spots, &["minecraft:cobweb".to_string()], 2, true, true) > 0 {
        runtime::with(|rt| rt.modules.auto_web.wait = delay);
    }
}

fn liquids(game: &mut Game<'_>) {
    let (on, water, lava, list, range, per_tick, delay) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(lf::ID),
            r.has(lf::ID, "liquids", "water"),
            r.has(lf::ID, "liquids", "lava"),
            r.list(lf::ID, "blocks").to_vec(),
            r.float(lf::ID, "range"),
            r.int(lf::ID, "per_tick") as usize,
            r.int(lf::ID, "delay") as u32,
        )
    });
    if !on
        || runtime::with(|rt| {
            let w = &mut rt.modules.liquid_filler.wait;
            *w = w.saturating_sub(1);
            *w > 0
        })
    {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let area = nk::Area { cube: false, range, up: 4, down: 4, flatten: false };
    let registry = &game.pack.assets.registry;
    let spots: Vec<[i32; 3]> = nk::around(&area, feet(game), eye)
        .into_iter()
        .map(|(p, _)| p)
        .filter(|&p| {
            registry.state(state(game, p)).is_some_and(|s| {
                let source = s.properties.get("level").is_some_and(|l| l == "0");
                source && ((water && &*s.name == "minecraft:water") || (lava && &*s.name == "minecraft:lava"))
            })
        })
        .collect();
    if build(game, &spots, &list, per_tick, true, true) > 0 {
        runtime::with(|rt| rt.modules.liquid_filler.wait = delay);
    }
}

fn self_web(game: &mut Game<'_>) {
    let (on, mode, range, doubles, turn) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(sw::ID),
            r.choice(sw::ID, "mode"),
            r.float(sw::ID, "range"),
            r.bool(sw::ID, "doubles"),
            r.bool(sw::ID, "turn_off"),
        )
    });
    if !on {
        return;
    }
    let f = feet(game);
    if mode == "smart" {
        let me = game.player.as_ref().map_or([0.0; 3], |p| [p.position.x, p.position.y, p.position.z]);
        let close = players(game, true)
            .iter()
            .any(|(_, o)| ((o[0] - me[0]).powi(2) + (o[1] - me[1]).powi(2) + (o[2] - me[2]).powi(2)).sqrt() <= range);
        if !close {
            return;
        }
    }
    let mut spots = vec![f];
    if doubles {
        spots.push([f[0], f[1] + 1, f[2]]);
    }
    if build(game, &spots, &["minecraft:cobweb".to_string()], 2, true, true) > 0 && turn {
        turn_off(sw::ID);
    }
}

fn spawn_proof(game: &mut Game<'_>) {
    let (on, list, range, per_tick, delay) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(sp::ID),
            r.list(sp::ID, "blocks").to_vec(),
            r.float(sp::ID, "range"),
            r.int(sp::ID, "per_tick") as usize,
            r.int(sp::ID, "delay") as u32,
        )
    });
    if !on
        || runtime::with(|rt| {
            let w = &mut rt.modules.spawn_proofer.wait;
            *w = w.saturating_sub(1);
            *w > 0
        })
    {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let me = feet(game);
    let area = nk::Area { cube: false, range, up: 2, down: 3, flatten: false };
    // A spot mobs could spawn on: open with room, over a full solid block (not where you stand).
    let spots: Vec<[i32; 3]> = nk::around(&area, me, eye)
        .into_iter()
        .map(|(p, _)| p)
        .filter(|&p| {
            p != me
                && game.res.facts().is_air(state(game, p))
                && game.res.facts().is_air(state(game, [p[0], p[1] + 1, p[2]]))
        })
        .filter(|&p| {
            let below = state(game, [p[0], p[1] - 1, p[2]]);
            let f = game.res.facts().get(below);
            f.full_collision && !f.replaceable && !game.res.facts().is_air(below)
        })
        .collect();
    if build(game, &spots, &list, per_tick, false, true) > 0 {
        runtime::with(|rt| rt.modules.spawn_proofer.wait = delay);
    }
}

/// Burrow: jump; once high enough the player's own cell gets the block, then the rubberband.
fn burrow(game: &mut Game<'_>) {
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(bu::ID) || r.panicked() {
            rt.modules.burrow = None;
            rt.modules.burrow_jump = false;
            return None;
        }
        Some((
            r.choice(bu::ID, "block"),
            r.bool(bu::ID, "automatic"),
            r.float(bu::ID, "trigger"),
            r.float(bu::ID, "rubberband"),
            r.bool(bu::ID, "only_in_holes"),
            r.bool(bu::ID, "center"),
            rt.modules.burrow,
        ))
    });
    let Some((block, automatic, trigger, rubber, only_holes, center, run)) = o else { return };
    let fail = |why: &str| {
        runtime::with(|rt| {
            rt.registry.notify(
                ::mors::core::NoticeKind::Info,
                ::mors::core::lang::trf("Burrow: {why}", &[("why", &::mors::core::lang::tr(why))]),
            )
        });
        turn_off(bu::ID);
    };
    let Some(p) = game.player.as_ref().map(|p| (p.position, p.ground.on_ground)) else { return };
    let cell = feet(game);
    let Some(run) = run else {
        // Starting: the cell must be free, the head clear, a block at hand.
        if !open(game, cell) {
            return fail("already burrowed");
        }
        if !(open(game, [cell[0], cell[1] + 2, cell[2]]) && open(game, [cell[0], cell[1] + 3, cell[2]])) {
            return fail("not enough room above");
        }
        let in_hole =
            [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().all(|d| solid(game, [cell[0] + d[0], cell[1], cell[2] + d[1]]));
        if only_holes && !in_hole {
            return fail("not in a hole");
        }
        let fits = |i: &str| bu::fits(block, i) && full_or_container(game, i);
        if block_slot(game, fits).is_none() {
            return fail("no block to use in the hotbar");
        }
        runtime::with(|rt| rt.modules.burrow = Some(bu::Run { cell, high: 0 }));
        if let Some(pl) = game.player.as_mut() {
            if center {
                pl.position.x = f64::from(cell[0]) + 0.5;
                pl.position.z = f64::from(cell[2]) + 0.5;
            }
        }
        runtime::with(|rt| rt.modules.burrow_jump = automatic);
        return;
    };
    let mut run = run;
    let go = run.tick(p.0.y, trigger);
    runtime::with(|rt| rt.modules.burrow = Some(run));
    if !go {
        return;
    }
    let item = |i: &str| bu::fits(block, i) && full_or_container(game, i);
    let Some(slot) = block_slot(game, item) else { return fail("no block to use in the hotbar") };
    let before = game.selected;
    game.selected = slot;
    let placed = place(game, run.cell, true, true, false);
    if game.selected != before {
        game.selected = before;
        game.remote_send_carried();
    }
    if placed {
        if let Some(pl) = game.player.as_mut() {
            pl.position.y += rubber;
        }
    }
    runtime::with(|rt| {
        rt.modules.burrow = None;
        rt.modules.burrow_jump = false;
    });
    turn_off(bu::ID);
}

/// A block item that can be put down (any block for Held's sake is the caller's choice).
fn full_or_container(game: &Game<'_>, item: &str) -> bool {
    game.pack.assets.registry.default_state(item).is_some()
}
