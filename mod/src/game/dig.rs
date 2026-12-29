// Nuker and Auto Farm, the game side. Added as `game::remote::mors_dig`, inside the server
// client's module, so the dig packets go out as the game's own (`PlayerAction` with the block
// change sequence, the client's break prediction) and the dig's progress is the server's
// (`destroy_progress`).
use crate::game::Game;
use ::mors::core::modules::{auto_farm as af, nuker as nk, vein_miner as vm};
use ::mors::core::runtime;
use horizon_protocol::packets::Empty;
use horizon_protocol::packets::play::{self, Serverbound as S};

/// PlayerAction codes as this client sends them (see `remote_mining_body`).
const START: i32 = 0;
const FINISH: i32 = 3;
const ABORT: i32 = 2;

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    if game.player.is_none() || game.remote.is_none() {
        return;
    }
    nuker(game);
    farm(game);
    vein(game);
    auto_break(game);
    echest(game);
    city(game);
    packet_mine(game);
    rebreak(game);
}

/// Instant Rebreak: the block the player last started digging, broken again by its finish alone
/// whenever something stands there again.
fn rebreak(game: &mut Game<'_>) {
    use ::mors::core::modules::instant_rebreak as ir;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ir::ID) && !r.panicked())
            .then(|| (r.int(ir::ID, "delay") as u32, r.bool(ir::ID, "pickaxe"), rt.modules.instant_rebreak))
    });
    let Some((delay, pickaxe, mut st)) = o else { return };
    let Some(pos) = st.pos else { return };
    if st.wait > 0 {
        st.wait -= 1;
    } else if block_name(game, pos).is_some()
        && !(pickaxe && !game.held().is_some_and(|h| h.item.ends_with("_pickaxe")))
    {
        let Some(eye) = game.eye_position() else { return };
        if nk::distance(eye, pos) <= 6.0 {
            dig_step(game, pos, true);
            st.wait = delay;
        }
    }
    runtime::with(|rt| rt.modules.instant_rebreak.wait = st.wait);
}

/// Auto City: with the dig queue empty, the side block of the nearest enemy's hole nearest to the
/// player queued (not bedrock, in reach); off once that one is dug when it turns off after one.
fn city(game: &mut Game<'_>) {
    use ::mors::core::modules::auto_city as ac;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ac::ID) && !r.panicked() && rt.modules.packet_mine.queue.is_empty()).then(|| {
            (
                r.float(ac::ID, "target_range"),
                r.float(ac::ID, "break_range"),
                r.bool(ac::ID, "turn_off"),
                r.bool(ac::ID, "mobs"),
                std::mem::take(&mut rt.modules.city_dug),
            )
        })
    });
    let Some((target_range, break_range, turn_off, mobs, dug)) = o else { return };
    if dug && turn_off {
        runtime::with(|rt| {
            if let Some(i) = rt.registry.index(ac::ID) {
                rt.registry.set_on(i, false);
            }
        });
        return;
    }
    let Some(p) =
        city_sides(game, target_range, break_range, mobs).into_iter().find(|&p| game.destroy_progress(p) > 0.0)
    else {
        return;
    };
    runtime::with(|rt| {
        rt.modules.packet_mine.add(p, 20);
        rt.modules.city_dug = true;
    });
}

/// The blocks by the nearest enemy (within `target_range`) to mine for a crystal, nearest first:
/// those of the four around their feet that aren't bedrock and are within `break_range`.
pub(in crate::game) fn city_sides(game: &Game<'_>, target_range: f64, break_range: f64, mobs: bool) -> Vec<[i32; 3]> {
    use ::mors::core::modules::auto_city as ac;
    let Some(eye) = game.eye_position() else { return Vec::new() };
    let Some((_, feet, _, _)) = crate::game::remote::mors_combat::enemy(game, target_range, true, mobs) else {
        return Vec::new();
    };
    let feet = [feet[0].floor() as i32, (feet[1] + 0.1).floor() as i32, feet[2].floor() as i32];
    ac::sides(feet, eye)
        .into_iter()
        .filter(|&p| {
            block_name(game, p).is_some_and(|n| n != "minecraft:bedrock" && n != "minecraft:barrier")
                && nk::distance(eye, p) <= break_range
        })
        .collect()
}

/// E-Chest Farmer: on the spot above the block looked at when it started, an ender chest placed
/// from the hotbar, then mined with a pickaxe without silk touch; until enough obsidian.
fn echest(game: &mut Game<'_>) {
    use ::mors::core::modules::echest_farmer as ef;
    let (on, amount, mut st) = runtime::with(|rt| {
        (
            rt.registry.is_on(ef::ID) && !rt.registry.panicked(),
            rt.registry.int(ef::ID, "amount") as u32,
            rt.modules.echest,
        )
    });
    let save = |st: ef::State| runtime::with(|rt| rt.modules.echest = st);
    let stop = |why: &str| {
        let why = ::mors::core::lang::tr(why).into_owned();
        runtime::with(|rt| {
            rt.modules.echest = ef::State::default();
            if let Some(i) = rt.registry.index(ef::ID) {
                rt.registry.set_on(i, false);
            }
            rt.registry.notify(::mors::core::NoticeKind::Info, why);
        });
    };
    if !on {
        if let (Some(p), Some(_)) = (st.spot, st.dig) {
            action(game, ABORT, p, 0);
        }
        if st.spot.is_some() {
            save(ef::State::default());
        }
        return;
    }
    let spot = match st.spot {
        Some(s) => s,
        None => {
            let Some(h) = game.pick() else {
                stop("E-Chest Farmer: look at the block to farm on");
                return;
            };
            let s = [h.pos[0], h.pos[1] + 1, h.pos[2]];
            st.spot = Some(s);
            s
        }
    };
    if st.wait > 0 {
        st.wait -= 1;
        save(st);
        return;
    }
    let obsidian: u32 = (0..36)
        .filter_map(|i| game.stack_in(i))
        .filter(|s| &*s.item == "minecraft:obsidian")
        .map(|s| s.count as u32)
        .sum();
    if obsidian >= amount {
        stop("E-Chest Farmer: done");
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    if nk::distance(eye, spot) > 4.5 {
        stop("E-Chest Farmer: the spot is out of reach");
        return;
    }
    match block_name(game, spot).as_deref() {
        Some("minecraft:ender_chest") => {
            let pick = (0..9).find(|&i| {
                game.stack_in(i)
                    .is_some_and(|s| s.item.ends_with("_pickaxe") && s.enchantment_level("minecraft:silk_touch") == 0)
            });
            let Some(pick) = pick else {
                stop("E-Chest Farmer: no pickaxe without silk touch in the hotbar");
                return;
            };
            game.selected = pick;
            game.remote_send_carried();
            let progress = if game.creative { 1.0 } else { game.destroy_progress(spot) };
            match st.dig {
                None => {
                    let seq = game.next_sequence();
                    if progress >= 1.0 {
                        break_now(game, spot, true);
                        st.wait = 2;
                    } else {
                        action(game, START, spot, seq);
                        st.dig = Some(progress);
                    }
                }
                Some(done) => {
                    let done = done + progress;
                    if done >= 1.0 {
                        break_now(game, spot, false);
                        st.dig = None;
                        st.wait = 2;
                    } else {
                        st.dig = Some(done);
                    }
                }
            }
            swing(game);
        }
        None => {
            st.dig = None;
            let Some(slot) = hotbar_with(game, "minecraft:ender_chest") else {
                stop("E-Chest Farmer: no ender chests in the hotbar");
                return;
            };
            game.selected = slot;
            use_on(game, [spot[0], spot[1] - 1, spot[2]], 1);
            swing(game);
            st.wait = 3;
        }
        Some(_) => {
            stop("E-Chest Farmer: the spot is taken by another block");
            return;
        }
    }
    save(st);
}

/// Auto Break: the attack button held while the crosshair is on a block, let go after.
fn auto_break(game: &mut Game<'_>) {
    use ::mors::core::modules::auto_break as ab;
    let (on, held) =
        runtime::with(|rt| (rt.registry.is_on(ab::ID) && !rt.registry.panicked(), rt.modules.auto_breaking));
    let aiming = on && game.playing() && game.pick().is_some() && game.crosshair_entity(true).is_none();
    if aiming {
        game.left = true;
    } else if held {
        game.left = false;
    }
    runtime::with(|rt| rt.modules.auto_breaking = aiming);
}

fn block_name(game: &Game<'_>, p: [i32; 3]) -> Option<String> {
    let state = game.world.block(p[0], p[1], p[2]);
    if game.res.facts().is_air(state) {
        return None;
    }
    game.pack.assets.registry.state(state).map(|s| s.name.to_string())
}

fn age(game: &Game<'_>, p: [i32; 3]) -> Option<u32> {
    let state = game.world.block(p[0], p[1], p[2]);
    game.pack.assets.registry.state(state)?.properties.get("age")?.parse().ok()
}

fn feet(game: &Game<'_>) -> [i32; 3] {
    let p = game.player.as_ref().map(|p| p.position).unwrap_or_default();
    [p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32]
}

/// Whether the eye sees the block (the first block on the way is this one).
fn seen(game: &Game<'_>, eye: [f64; 3], p: [i32; 3]) -> bool {
    let to = [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5, f64::from(p[2]) + 0.5];
    let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len < 1e-6 {
        return true;
    }
    let dir = [d[0] / len, d[1] / len, d[2] / len];
    game.clip_ray(eye, dir, len + 0.5).is_none_or(|h| h.pos == p)
}

fn swing(game: &mut Game<'_>) {
    game.swing_arm();
    game.send(S::Punch(Empty));
}

thread_local! {
    /// A dig packet of Mors' own is on its way (Packet Mine lets it through).
    static OWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn action(game: &mut Game<'_>, action: i32, pos: [i32; 3], sequence: i32) {
    OWN.set(true);
    game.send(S::PlayerAction(play::PlayerAction { action, pos, direction: 1, sequence }));
    OWN.set(false);
}

/// A tick of digging `pos`, as far as `done` says it is (1 is broken). Whether it broke now;
/// None if it can't be dug at all.
pub(in crate::game) fn work(game: &mut Game<'_>, pos: [i32; 3], done: &mut Option<([i32; 3], f32)>) -> Option<bool> {
    let progress = if game.creative { 1.0 } else { game.destroy_progress(pos) };
    if !(progress > 0.0) {
        return None;
    }
    // Another block now: the dig before is given up.
    if let Some((old, _)) = done.take_if(|d| d.0 != pos) {
        action(game, ABORT, old, 0);
    }
    let broke = match done {
        None if progress >= 1.0 => {
            break_now(game, pos, true);
            true
        }
        None => {
            let seq = game.next_sequence();
            action(game, START, pos, seq);
            *done = Some((pos, progress));
            false
        }
        Some((_, d)) => {
            *d += progress;
            let broke = *d >= 1.0;
            if broke {
                break_now(game, pos, false);
                *done = None;
            }
            broke
        }
    };
    swing(game);
    Some(broke)
}

/// A dig started and dropped at once (Notebot: that sounds a note block).
pub(in crate::game) fn tap(game: &mut Game<'_>, pos: [i32; 3]) {
    for code in [START, ABORT] {
        let seq = game.next_sequence();
        action(game, code, pos, seq);
    }
}

/// Packet Mine: the game's own start of a dig is queued instead of sent, and its abort dropped.
pub(in crate::game) fn packet_mine_outgoing(packet: &S) -> bool {
    use ::mors::core::modules::packet_mine as pm;
    let S::PlayerAction(a) = packet else { return false };
    if !OWN.get() && a.action == START {
        runtime::with(|rt| rt.modules.instant_rebreak.pos = Some(a.pos));
    }
    if OWN.get() || !matches!(a.action, START | ABORT) {
        return false;
    }
    runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(pm::ID) || r.panicked() {
            return false;
        }
        if a.action == START {
            let max = r.int(pm::ID, "queue") as usize;
            rt.modules.packet_mine.add(a.pos, max);
        }
        true
    })
}

/// Packet Mine: the front of the queue dug by packets, whatever the player looks at.
fn packet_mine(game: &mut Game<'_>) {
    use ::mors::core::modules::packet_mine as pm;
    let (on, range, mut st) = runtime::with(|rt| {
        let r = &rt.registry;
        // Auto City digs through this queue too.
        let city = r.is_on(::mors::core::modules::auto_city::ID) || rt.modules.city_dug;
        let range = if city {
            r.float(::mors::core::modules::auto_city::ID, "break_range").max(r.float(pm::ID, "range"))
        } else {
            r.float(pm::ID, "range")
        };
        ((r.is_on(pm::ID) || city) && !r.panicked(), range, rt.modules.packet_mine.clone())
    });
    if !on {
        if !st.queue.is_empty() {
            if st.done.is_some() {
                action(game, ABORT, st.queue[0], 0);
            }
            runtime::with(|rt| rt.modules.packet_mine = pm::State::default());
        }
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    // Gone or out of reach: off the queue.
    while let Some(&p) = st.queue.first() {
        if block_name(game, p).is_some() && nk::distance(eye, p) <= range {
            break;
        }
        if st.done.take().is_some() && block_name(game, p).is_some() {
            action(game, ABORT, p, 0);
        }
        st.queue.remove(0);
    }
    if let Some(&p) = st.queue.first() {
        let progress = if game.creative { 1.0 } else { game.destroy_progress(p) };
        match st.done {
            None if progress > 0.0 => {
                if progress >= 1.0 {
                    break_now(game, p, true);
                    st.queue.remove(0);
                } else {
                    let seq = game.next_sequence();
                    action(game, START, p, seq);
                    st.done = Some(progress);
                }
                swing(game);
            }
            None => {}
            Some(d) => {
                let d = d + progress;
                if d >= 1.0 {
                    break_now(game, p, false);
                    st.done = None;
                    st.queue.remove(0);
                } else {
                    st.done = Some(d);
                }
                swing(game);
            }
        }
    }
    runtime::with(|rt| rt.modules.packet_mine = st);
}

/// Breaks the block now: the start packet (and the finish one for a survival dig that is
/// done), the break predicted on this client.
fn break_now(game: &mut Game<'_>, pos: [i32; 3], start: bool) {
    let state = game.world.block(pos[0], pos[1], pos[2]);
    let seq = game.next_sequence();
    game.predict_break(pos, state, seq);
    action(game, if start { START } else { FINISH }, pos, seq);
}

/// A dig of Mors' own for another module: its start, or its finish (the break predicted).
pub(in crate::game) fn dig_step(game: &mut Game<'_>, pos: [i32; 3], finish: bool) {
    let seq = game.next_sequence();
    if finish {
        let state = game.world.block(pos[0], pos[1], pos[2]);
        game.predict_break(pos, state, seq);
    }
    action(game, if finish { FINISH } else { START }, pos, seq);
    swing(game);
}

fn nuker(game: &mut Game<'_>) {
    struct O {
        on: bool,
        area: nk::Area,
        walls: bool,
        delay: u32,
        per_tick: usize,
        smash: bool,
        sort: &'static str,
        list: &'static str,
        blocks: Vec<String>,
        swing: bool,
        only_tool: bool,
        pause: bool,
    }
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        let mode = r.choice(nk::ID, "mode");
        O {
            on: r.is_on(nk::ID),
            area: nk::Area {
                cube: r.choice(nk::ID, "shape") == "cube",
                range: r.float(nk::ID, "range"),
                up: r.int(nk::ID, "up") as i32,
                down: r.int(nk::ID, "down") as i32,
                flatten: mode == "flatten",
            },
            walls: r.bool(nk::ID, "walls"),
            delay: r.int(nk::ID, "delay") as u32,
            per_tick: r.int(nk::ID, "per_tick") as usize,
            smash: mode == "smash",
            sort: r.choice(nk::ID, "sort"),
            list: r.choice(nk::ID, "list"),
            blocks: r.list(nk::ID, "blocks").to_vec(),
            swing: r.bool(nk::ID, "swing"),
            only_tool: r.bool(nk::ID, "only_tool"),
            pause: r.bool(nk::ID, "ignore_inventory"),
        }
    });
    let dig = runtime::with(|rt| rt.modules.nuker.dig);
    if !o.on || (o.pause && !game.playing()) {
        if let Some(d) = dig {
            action(game, ABORT, d.pos, 0);
            runtime::with(|rt| rt.modules.nuker.dig = None);
        }
        return;
    }
    let wait = runtime::with(|rt| {
        let w = &mut rt.modules.nuker.wait;
        *w = w.saturating_sub(1);
        *w
    });
    let Some(eye) = game.eye_position() else { return };
    // A dig under way goes on while its block is still there and in reach.
    if let Some(mut d) = dig {
        let gone = block_name(game, d.pos).is_none() || nk::distance(eye, d.pos) > o.area.range + 0.5;
        if gone {
            if block_name(game, d.pos).is_some() {
                action(game, ABORT, d.pos, 0);
            }
            runtime::with(|rt| rt.modules.nuker.dig = None);
        } else {
            d.done += game.destroy_progress(d.pos);
            if o.swing {
                swing(game);
            }
            if d.done >= 1.0 {
                break_now(game, d.pos, false);
                runtime::with(|rt| {
                    rt.modules.nuker.dig = None;
                    rt.modules.nuker.wait = o.delay;
                });
            } else {
                runtime::with(|rt| rt.modules.nuker.dig = Some(d));
            }
            return;
        }
    }
    if wait > 0 {
        return;
    }
    let mut list = nk::around(&o.area, feet(game), eye);
    nk::sort(&mut list, o.sort);
    let mut broken = 0;
    for (pos, _) in list {
        let Some(name) = block_name(game, pos) else { continue };
        if nk::skipped(&name) || !nk::listed(o.list, &o.blocks, &name) {
            continue;
        }
        let hardness = game.res.facts().get(game.world.block(pos[0], pos[1], pos[2])).hardness;
        if hardness < 0.0 && !game.creative {
            continue;
        }
        if !o.walls && !seen(game, eye, pos) {
            continue;
        }
        if o.only_tool && !game.creative && game.items().mining_speed(game.held(), &name) <= 1.0 {
            continue;
        }
        let progress = if game.creative { 1.0 } else { game.destroy_progress(pos) };
        if progress <= 0.0 {
            continue;
        }
        let instant = progress >= 1.0;
        if !instant {
            if o.smash || broken > 0 {
                continue;
            }
            // A slow block: started here, dug over the next ticks.
            game.remote_send_carried();
            let seq = game.next_sequence();
            action(game, START, pos, seq);
            if o.swing {
                swing(game);
            }
            runtime::with(|rt| rt.modules.nuker.dig = Some(nk::Dig { pos, done: progress }));
            return;
        }
        if broken == 0 {
            game.remote_send_carried();
        }
        break_now(game, pos, true);
        broken += 1;
        if broken >= o.per_tick {
            break;
        }
    }
    if broken > 0 {
        if o.swing {
            swing(game);
        }
        runtime::with(|rt| rt.modules.nuker.wait = o.delay);
    }
}

/// A hotbar slot holding `item`.
fn hotbar_with(game: &Game<'_>, item: &str) -> Option<usize> {
    (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == item))
}

/// A right click with the main hand on the top of `pos` (planting, bone meal) or its centre.
fn use_on(game: &mut Game<'_>, pos: [i32; 3], face: u8) {
    game.remote_send_carried();
    let seq = game.next_sequence();
    game.send(S::UseItemOn(play::UseItemOn {
        hand: 0,
        pos,
        face: i32::from(face),
        cursor: [0.5, if face == 1 { 1.0 } else { 0.5 }, 0.5],
        inside: false,
        world_border: false,
        sequence: seq,
    }));
}

fn farm(game: &mut Game<'_>) {
    let (on, range, crops, grown_only, replant, plant, bonemeal, fortune, delay, per_tick, back, swing_on) =
        runtime::with(|rt| {
            let r = &rt.registry;
            (
                r.is_on(af::ID),
                r.float(af::ID, "range"),
                r.list(af::ID, "crops").to_vec(),
                r.bool(af::ID, "grown_only"),
                r.bool(af::ID, "replant"),
                r.bool(af::ID, "plant"),
                r.bool(af::ID, "bonemeal"),
                r.bool(af::ID, "fortune"),
                r.int(af::ID, "delay") as u32,
                r.int(af::ID, "per_tick") as usize,
                r.bool(af::ID, "switch_back"),
                r.bool(af::ID, "swing"),
            )
        });
    if !on || !game.playing() || game.using.is_some() {
        if !on && let Some(slot) = runtime::with(|rt| rt.modules.auto_farm.switched_from.take()) {
            if back {
                game.selected = slot;
            }
            runtime::with(|rt| rt.modules.auto_farm.replant.clear());
        }
        return;
    }
    let wait = runtime::with(|rt| {
        let w = &mut rt.modules.auto_farm.wait;
        *w = w.saturating_sub(1);
        *w
    });
    if wait > 0 {
        return;
    }
    let Some(eye) = game.eye_position() else { return };
    let take = |game: &mut Game<'_>, slot: usize| {
        if game.selected != slot {
            let from = game.selected;
            runtime::with(|rt| {
                rt.modules.auto_farm.switched_from.get_or_insert(from);
            });
            game.selected = slot;
        }
    };
    // Replanting first: the soil of a crop just harvested, once the server took the crop away.
    let pending = runtime::with(|rt| std::mem::take(&mut rt.modules.auto_farm.replant));
    let mut keep = Vec::new();
    let mut acted = false;
    for (soil, seed, left) in pending {
        let above = [soil[0], soil[1] + 1, soil[2]];
        if acted || block_name(game, above).is_some() {
            if left > 0 && block_name(game, above).is_none() {
                keep.push((soil, seed, left - 1));
            }
            continue;
        }
        if let Some(slot) = hotbar_with(game, seed) {
            take(game, slot);
            use_on(game, soil, 1);
            acted = true;
        } else if left > 0 {
            keep.push((soil, seed, left - 1));
        }
    }
    runtime::with(|rt| rt.modules.auto_farm.replant = keep);
    if acted {
        if swing_on {
            swing(game);
        }
        runtime::with(|rt| rt.modules.auto_farm.wait = delay);
        return;
    }
    let area = nk::Area { cube: false, range, up: 3, down: 2, flatten: false };
    let mut harvested = 0;
    for (pos, _) in nk::around(&area, feet(game), eye) {
        let Some(name) = block_name(game, pos) else {
            // Bare farmland: plant the first seed in the hotbar.
            continue;
        };
        if !af::wanted(&crops, &name) {
            if plant && (name == "minecraft:farmland" || name == "minecraft:soul_sand") && harvested == 0 {
                let above = [pos[0], pos[1] + 1, pos[2]];
                if block_name(game, above).is_none() {
                    let slot = (0..9).find(|&i| {
                        game.stack_in(i).is_some_and(|s| {
                            crops
                                .iter()
                                .filter_map(|c| af::seed(c))
                                .any(|seed| seed == &*s.item && af::soil(seed) == name)
                        })
                    });
                    if let Some(slot) = slot {
                        take(game, slot);
                        use_on(game, pos, 1);
                        acted = true;
                        break;
                    }
                }
            }
            continue;
        }
        let below = block_name(game, [pos[0], pos[1] - 1, pos[2]]).unwrap_or_default();
        match af::act(&name, age(game, pos), &below, grown_only, bonemeal) {
            Some(af::Act::Harvest) => {
                if fortune
                    && let Some(slot) =
                        (0..9).max_by_key(|&i| game.stack_in(i).map_or(0, |s| s.enchantment_level("minecraft:fortune")))
                {
                    if game.stack_in(slot).is_some_and(|s| s.enchantment_level("minecraft:fortune") > 0) {
                        take(game, slot);
                    }
                }
                let progress = if game.creative { 1.0 } else { game.destroy_progress(pos) };
                if progress < 1.0 {
                    continue;
                }
                if harvested == 0 {
                    game.remote_send_carried();
                }
                break_now(game, pos, true);
                if replant && let Some(seed) = af::seed(&name) {
                    runtime::with(|rt| rt.modules.auto_farm.replant.push(([pos[0], pos[1] - 1, pos[2]], seed, 20)));
                }
                harvested += 1;
                if harvested >= per_tick {
                    break;
                }
            }
            Some(af::Act::Pick) if harvested == 0 => {
                use_on(game, pos, 1);
                acted = true;
                break;
            }
            Some(af::Act::Grow) if harvested == 0 => {
                if let Some(slot) = hotbar_with(game, "minecraft:bone_meal") {
                    take(game, slot);
                    use_on(game, pos, 1);
                    acted = true;
                    break;
                }
            }
            _ => {}
        }
    }
    if harvested > 0 || acted {
        if swing_on {
            swing(game);
        }
        runtime::with(|rt| rt.modules.auto_farm.wait = delay);
    } else if back && let Some(slot) = runtime::with(|rt| rt.modules.auto_farm.switched_from.take()) {
        game.selected = slot;
    }
}

/// Vein Miner: after the player breaks a listed block, the connected ones of its kind.
fn vein(game: &mut Game<'_>) {
    let (on, list, max, range, diagonal) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(vm::ID),
            r.list(vm::ID, "blocks").to_vec(),
            r.int(vm::ID, "max") as usize,
            r.float(vm::ID, "range"),
            r.bool(vm::ID, "diagonal"),
        )
    });
    if !on {
        runtime::with(|rt| rt.modules.vein_miner = Default::default());
        return;
    }
    // The block the player digs; once it is gone, its vein is queued.
    let digging =
        game.remote.as_ref().and_then(|r| r.is_destroying.then_some(r.destroying).flatten()).map(|(p, _, _)| p);
    if let Some(p) = digging {
        if let Some(name) = block_name(game, p).filter(|n| vm::wanted(&list, n)) {
            runtime::with(|rt| rt.modules.vein_miner.digging = Some((p, name)));
        }
    } else if let Some((p, name)) = runtime::with(|rt| rt.modules.vein_miner.digging.take()) {
        if block_name(game, p).is_none() {
            let found = vm::vein(p, |q| block_name(game, q).as_deref() == Some(name.as_str()), max, diagonal);
            runtime::with(|rt| rt.modules.vein_miner.queue.extend(found));
        }
    }
    let Some(eye) = game.eye_position() else { return };
    // The dig under way, as Nuker's.
    if let Some(mut d) = runtime::with(|rt| rt.modules.vein_miner.dig) {
        if block_name(game, d.pos).is_none() || nk::distance(eye, d.pos) > range + 0.5 {
            runtime::with(|rt| rt.modules.vein_miner.dig = None);
        } else {
            d.done += game.destroy_progress(d.pos);
            swing(game);
            if d.done >= 1.0 {
                break_now(game, d.pos, false);
                runtime::with(|rt| rt.modules.vein_miner.dig = None);
            } else {
                runtime::with(|rt| rt.modules.vein_miner.dig = Some(d));
            }
            return;
        }
    }
    if digging.is_some() {
        return;
    }
    // The next queued block still there and in reach, nearest first.
    let next = runtime::with(|rt| {
        let q = &mut rt.modules.vein_miner.queue;
        q.sort_by(|a, b| nk::distance(eye, *b).total_cmp(&nk::distance(eye, *a)));
        q.pop()
    });
    let Some(pos) = next else { return };
    if block_name(game, pos).is_none() || nk::distance(eye, pos) > range {
        return;
    }
    let progress = if game.creative { 1.0 } else { game.destroy_progress(pos) };
    if progress <= 0.0 {
        return;
    }
    game.remote_send_carried();
    if progress >= 1.0 {
        break_now(game, pos, true);
    } else {
        let seq = game.next_sequence();
        action(game, START, pos, seq);
        runtime::with(|rt| rt.modules.vein_miner.dig = Some(nk::Dig { pos, done: progress }));
    }
    swing(game);
}
