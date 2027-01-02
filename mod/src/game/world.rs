// The world for modules, the game side: entity snapshots, the frame's scene drawn into the view,
// its labels on the HUD, and ESP's glow. Added as `game::mors_world`.
use crate::game::Game;
use ::mors::core::modules::{
    anti_bot, block_esp, block_outline, breadcrumbs, claim_draw, esp, hole_esp, item_esp, logout_spots, nametags,
    new_chunks, notifier, storage_esp, tnt_timer, tracers, trajectories, void_esp, waypoints,
};
use ::mors::core::runtime;
use ::mors::core::scene::{Label, Scene, Shape, box_edges, box_faces};
use ::mors::core::world::{Class, Entity, View};
use horizon_client::hud::HudBatch;
use horizon_client::world_geometry::WorldGeometry;
use mod_api::{WorldDepth, WorldLine, WorldQuad};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

thread_local! {
    /// The last view's labels and view, for the HUD.
    static LABELS: RefCell<(Vec<Label>, Option<View>)> = const { RefCell::new((Vec::new(), None)) };
    /// Storage ESP's containers, from the last tick.
    static STORAGE: RefCell<Vec<storage_esp::Storage>> = const { RefCell::new(Vec::new()) };
    /// Block ESP's chunks scanned so far, and its boxes from the last tick.
    static BLOCKS: RefCell<Option<BlockScan>> = const { RefCell::new(None) };
    static FOUND: RefCell<Vec<block_esp::Found>> = const { RefCell::new(Vec::new()) };
    /// Entity id → outline colour (RGB), from the last tick.
    static GLOW: RefCell<HashMap<u32, u32>> = RefCell::new(HashMap::new());
    /// Entity id → Chams colour (a vertex colour), from the last tick.
    static CHAMS: RefCell<HashMap<u32, u32>> = RefCell::new(HashMap::new());
    /// The world Logout Spots last saw (its spots belong to it).
    static LOGOUT_WORLD: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Hole ESP's holes, rescanned every few ticks.
    static HOLES: RefCell<(u32, Vec<hole_esp::Hole>)> = const { RefCell::new((0, Vec::new())) };
    static PLATES: RefCell<(u32, Vec<::mors::core::modules::bed_plates::Plate>)> = const { RefCell::new((0, Vec::new())) };
    /// Void ESP's holes, rescanned every second.
    static VOIDS: RefCell<(u32, Vec<[i32; 3]>)> = const { RefCell::new((0, Vec::new())) };
    /// Light Overlay's spots (and whether mobs spawn there always), Tunnel ESP's cells; each with
    /// the ticks counted to its next scan.
    static LIGHTS: RefCell<(u32, Vec<([i32; 3], bool)>)> = const { RefCell::new((0, Vec::new())) };
    static TUNNELS: RefCell<(u32, Vec<[i32; 3]>)> = const { RefCell::new((0, Vec::new())) };
}

/// Anti Bot: whether a player entity is a fake one.
pub(in crate::game) fn is_bot(game: &Game<'_>, id: u32) -> bool {
    let (on, tab, name) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(anti_bot::ID), r.bool(anti_bot::ID, "tab"), r.bool(anti_bot::ID, "name"))
    });
    if !on
        || game.remote_player_name(id).is_none()
            && game.mobs.iter().find(|m| m.id == id).is_none_or(|m| m.kind.id != "minecraft:player")
    {
        return false;
    }
    let listed = game.remote_player_uuid(id).is_some_and(|u| crate::game::remote::mors_watch::listed(game, u));
    anti_bot::bot(listed, game.remote_player_name(id), tab, name)
}

/// Teams: a player of the player's own team (scoreboard team or its colour).
pub(in crate::game) fn teammate(game: &Game<'_>, id: u32) -> bool {
    use ::mors::core::modules::teams;
    let (on, by_team, by_color) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(teams::ID), r.bool(teams::ID, "scoreboard"), r.bool(teams::ID, "color"))
    });
    if !on {
        return false;
    }
    let Some(name) = game.remote_player_name(id) else { return false };
    let own = game.remote.as_ref().map(|r| r.profile_name.as_str()).unwrap_or_default();
    let team_of = |n: &str| {
        game.score.board.teams.iter().find(|t| t.players.contains(n)).map(|t| (t.name.as_str(), t.color.as_deref()))
    };
    teams::allied(team_of(own), team_of(name), by_team, by_color)
}

/// A mob the attacking modules leave alone: a bot (Anti Bot) or a teammate (Teams).
pub(in crate::game) fn not_target(game: &Game<'_>, id: u32) -> bool {
    is_bot(game, id) || teammate(game, id) || unlocked(game, id)
}

/// Target Lock: a player the lock keeps out of the attacking modules' way.
fn unlocked(game: &Game<'_>, id: u32) -> bool {
    use ::mors::core::modules::target_lock as tl;
    if !game.mobs.iter().any(|m| m.id == id && m.kind.id == "minecraft:player") {
        return false;
    }
    runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(tl::ID) || r.panicked() {
            return false;
        }
        if r.choice(tl::ID, "mode") == "filter" {
            let name = game.remote_player_name(id).unwrap_or_default();
            return !tl::passes(r.list(tl::ID, "names"), r.choice(tl::ID, "filter") == "whitelist", name);
        }
        let now = now_ms();
        let range = r.float(tl::ID, "range");
        let me = game.player.as_ref().map(|p| p.position);
        let near = |lid: u32| {
            game.mobs.iter().find(|m| m.id == lid).zip(me).is_some_and(|(m, p)| {
                let d = [m.position.x - p.x, m.position.y - p.y, m.position.z - p.z];
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() <= range
            })
        };
        rt.modules.target_lock.locked.retain(|&(lid, until)| until > now && near(lid));
        if rt.modules.target_lock.locked.is_empty() {
            return r.bool(tl::ID, "none_unlocked");
        }
        !rt.modules.target_lock.locked.iter().any(|l| l.0 == id)
    })
}

/// Target Lock: the player the player hits is locked on.
pub(in crate::game) fn lock_on(game: &Game<'_>, id: u32) {
    use ::mors::core::modules::target_lock as tl;
    if !game.mobs.iter().any(|m| m.id == id && m.kind.id == "minecraft:player") {
        return;
    }
    let now = now_ms();
    runtime::with(|rt| {
        let r = &rt.registry;
        if r.is_on(tl::ID) && r.choice(tl::ID, "mode") == "temporary" {
            let until = now + r.int(tl::ID, "time") as u64 * 1000;
            rt.modules.target_lock.lock(id, until);
        }
    });
}

/// Stash Finder: chunks with enough storage blocks, reported once each, every 5 seconds.
fn stashes_tick(game: &Game<'_>) {
    use ::mors::core::modules::stash_finder as sf;
    let (on, tick) =
        runtime::with(|rt| (rt.registry.is_on(sf::ID) && !rt.registry.panicked(), rt.modules.server_ticks));
    if !on || tick % 100 != 0 || game.player.is_none() {
        return;
    }
    let (min, distance, kinds) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.int(sf::ID, "min") as usize,
            r.int(sf::ID, "distance") as f64,
            sf::STORAGE.iter().copied().filter(|k| r.has(sf::ID, "blocks", k)).collect::<Vec<_>>(),
        )
    });
    let registry = &game.pack.assets.registry;
    let mut chunks: HashMap<(i32, i32), (usize, [i32; 3])> = HashMap::new();
    for (&(x, y, z), _) in game.world.block_entities.iter() {
        let Some(state) = registry.state(game.world.block(x, y, z)) else { continue };
        if sf::kind(&state.name).is_some_and(|k| kinds.contains(&k)) {
            let e = chunks.entry((x >> 4, z >> 4)).or_insert((0, [x, y, z]));
            e.0 += 1;
        }
    }
    let dim = game.dim.id().to_string();
    let mut fresh = Vec::new();
    runtime::with(|rt| {
        let found = &mut rt.modules.stash_finder.found;
        for ((cx, cz), (n, at)) in chunks {
            let far = ((f64::from(cx) * 16.0).powi(2) + (f64::from(cz) * 16.0).powi(2)).sqrt() >= distance;
            if n >= min && far && !found.iter().any(|(d, x, z)| *d == dim && *x == cx && *z == cz) {
                found.push((dim.clone(), cx, cz));
                fresh.push(format!("Stash: {n} storage blocks at {} {} {} ({dim})", at[0], at[1], at[2]));
                rt.registry.notify(
                    ::mors::core::registry::NoticeKind::Good,
                    ::mors::core::lang::trf(
                        "Stash: {n} storage blocks at {x} {y} {z} ({dim})",
                        &[
                            ("n", &n.to_string()),
                            ("x", &at[0].to_string()),
                            ("y", &at[1].to_string()),
                            ("z", &at[2].to_string()),
                            ("dim", &dim),
                        ],
                    ),
                );
            }
        }
    });
    if !fresh.is_empty() {
        use std::io::Write;
        let path = game.native_data_dir(::mors::ID).join("stashes.txt");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all((fresh.join("\n") + "\n").as_bytes());
        }
    }
}

/// Mob Owners: a label over each tamed mob in range naming its owner.
fn owner_labels(game: &Game<'_>, partial: f64, scene: &mut Scene) {
    use ::mors::core::modules::mob_owners as mo;
    let (on, range) = runtime::with(|rt| (rt.registry.is_on(mo::ID), rt.registry.float(mo::ID, "range")));
    let Some(p) = game.player.as_ref().filter(|_| on) else { return };
    for m in game.mobs.iter().filter(|m| !m.removed) {
        let Some(owner) = m.extra.owner else { continue };
        let at = [
            lerp(m.previous.x, m.position.x, partial),
            lerp(m.previous.y, m.position.y, partial),
            lerp(m.previous.z, m.position.z, partial),
        ];
        if (at[0] - p.position.x).powi(2) + (at[1] - p.position.y).powi(2) + (at[2] - p.position.z).powi(2)
            > range * range
        {
            continue;
        }
        let uuid = mo::uuid(owner);
        let name = game
            .remote
            .as_ref()
            .and_then(|r| r.tab_players.get(&uuid))
            .map(|t| t.name.clone())
            .unwrap_or_else(|| format!("{:08x}…", (uuid >> 96) as u32));
        let top = m.bounds().max_position().y;
        scene.labels.push(Label {
            at: [at[0], at[1] + (top - m.position.y) + 0.5, at[2]],
            lines: vec![(name, ::mors::core::scene::argb(0xFFAA00FF, Some(0xff)))],
            background: true,
            scale: 1.0,
        });
    }
}

/// A block's id at a position.
fn block_id(game: &Game<'_>, x: i32, y: i32, z: i32) -> String {
    game.pack.assets.registry.state(game.world.block(x, y, z)).map(|s| s.name.to_string()).unwrap_or_default()
}

/// Hole ESP: the holes around the player, every 10 ticks.
/// Marker: the file read once, written back when the marks change.
fn markers_tick(game: &Game<'_>) {
    use ::mors::core::modules::marker as mk;
    let path = game.native_data_dir(::mors::ID).join("markers.txt");
    if !runtime::with(|rt| std::mem::replace(&mut rt.modules.markers_loaded, true)) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        runtime::with(|rt| rt.modules.markers = mk::Marks::load(&text));
    }
    let save = runtime::with(|rt| std::mem::take(&mut rt.modules.markers.dirty).then(|| rt.modules.markers.save()));
    if let Some(text) = save {
        let _ = std::fs::write(&path, text);
    }
}

/// Bed Plates: the beds in range and their walls, every 10 ticks.
fn plates_tick(game: &Game<'_>) {
    use ::mors::core::modules::{bed_defender as bd, bed_plates as bp};
    let (on, range, layers) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(bp::ID) && !r.panicked(), r.int(bp::ID, "range") as i32, r.int(bp::ID, "layers") as i32)
    });
    let due = PLATES.with_borrow_mut(|(t, p)| {
        *t += 1;
        if !on {
            p.clear();
        }
        on && *t % 10 == 1
    });
    let Some(me) = game.player.as_ref().filter(|_| due) else { return };
    let registry = &game.pack.assets.registry;
    let name = |x: i32, y: i32, z: i32| {
        let s = game.world.block(x, y, z);
        if game.res.facts().is_air(s) { None } else { registry.state(s).map(|st| st.name.to_string()) }
    };
    let (fx, fy, fz) = (me.position.x.floor() as i32, me.position.y.floor() as i32, me.position.z.floor() as i32);
    let mut plates = Vec::new();
    for x in fx - range..=fx + range {
        for z in fz - range..=fz + range {
            for y in fy - 8..=fy + 8 {
                let Some(st) = registry.state(game.world.block(x, y, z)) else { continue };
                if !st.name.ends_with("_bed") || !st.properties.get("part").is_some_and(|p| p == "head") {
                    continue;
                }
                let n = st.name.to_string();
                let Some(foot) = [[1, 0], [-1, 0], [0, 1], [0, -1]]
                    .iter()
                    .map(|d| [x + d[0], y, z + d[1]])
                    .find(|p| name(p[0], p[1], p[2]).is_some_and(|m| m == n))
                else {
                    continue;
                };
                let walls = bd::shell([[x, y, z], foot], layers, false, false)
                    .into_iter()
                    .filter_map(|c| name(c[0], c[1], c[2]))
                    .filter(|m| !m.ends_with("_bed"));
                let at = [
                    (f64::from(x) + f64::from(foot[0])) / 2.0 + 0.5,
                    f64::from(y) + 1.6,
                    (f64::from(z) + f64::from(foot[2])) / 2.0 + 0.5,
                ];
                plates.push(bp::Plate { at, blocks: bp::counted(walls) });
            }
        }
    }
    PLATES.with_borrow_mut(|(_, p)| *p = plates);
}

fn holes_tick(game: &Game<'_>) {
    let (on, range, height, doubles) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(hole_esp::ID),
            r.int(hole_esp::ID, "range") as i32,
            r.int(hole_esp::ID, "height") as i32,
            r.bool(hole_esp::ID, "doubles"),
        )
    });
    let due = HOLES.with_borrow_mut(|(t, h)| {
        *t += 1;
        if !on {
            h.clear();
        }
        on && *t % 10 == 1
    });
    let Some(p) = game.player.as_ref().filter(|_| due) else { return };
    let (cx, cy, cz) = (p.position.x.floor() as i32, p.position.y.floor() as i32, p.position.z.floor() as i32);
    let mut cache: HashMap<[i32; 3], hole_esp::Wall> = HashMap::new();
    let block = |x: i32, y: i32, z: i32| {
        *cache.entry([x, y, z]).or_insert_with(|| {
            if game.res.facts().is_air(game.world.block(x, y, z)) {
                hole_esp::Wall::Open
            } else {
                hole_esp::wall(&block_id(game, x, y, z))
            }
        })
    };
    let block = std::cell::RefCell::new(block);
    let read = |x: i32, y: i32, z: i32| (block.borrow_mut())(x, y, z);
    let mut found = Vec::new();
    for x in cx - range..=cx + range {
        for z in cz - range..=cz + range {
            for y in cy - height..=cy + height {
                if let Some(h) = hole_esp::hole_at([x, y, z], doubles, &read) {
                    found.push(h);
                }
            }
        }
    }
    HOLES.with_borrow_mut(|(_, h)| *h = found);
}

/// Void ESP: open blocks in the bedrock floor (and the Nether's roof) around the player.
fn voids_tick(game: &Game<'_>) {
    let (on, range) =
        runtime::with(|rt| (rt.registry.is_on(void_esp::ID), rt.registry.int(void_esp::ID, "range") as i32));
    let due = VOIDS.with_borrow_mut(|(t, v)| {
        *t += 1;
        if !on {
            v.clear();
        }
        on && *t % 20 == 1
    });
    let Some(p) = game.player.as_ref().filter(|_| due) else { return };
    let (cx, cz) = (p.position.x.floor() as i32, p.position.z.floor() as i32);
    let bottom = game.world.bottom_y();
    let mut layers = vec![bottom];
    if game.dim.id().contains("nether") {
        layers.push(127);
    }
    let mut found = Vec::new();
    for y in layers {
        for x in cx - range..=cx + range {
            for z in cz - range..=cz + range {
                if !game.world.loaded(x, z) {
                    continue;
                }
                let state = game.world.block(x, y, z);
                if game.res.facts().is_air(state) {
                    found.push([x, y, z]);
                }
            }
        }
    }
    VOIDS.with_borrow_mut(|(_, v)| *v = found);
}

/// Whether a block holds a standing mob or walls a tunnel: full collision.
fn full_block(game: &Game<'_>, x: i32, y: i32, z: i32) -> bool {
    let s = game.world.block(x, y, z);
    !game.res.facts().is_air(s) && game.res.facts().get(s).full_collision
}

/// Light Overlay: the spawnable spots around the player, every 10 ticks.
fn lights_tick(game: &Game<'_>) {
    use ::mors::core::modules::light_overlay as lo;
    let (on, h, v) = runtime::with(|rt| {
        (
            rt.registry.is_on(lo::ID),
            rt.registry.int(lo::ID, "horizontal") as i32,
            rt.registry.int(lo::ID, "vertical") as i32,
        )
    });
    let due = LIGHTS.with_borrow_mut(|(t, l)| {
        *t += 1;
        if !on {
            l.clear();
        }
        on && *t % 10 == 1
    });
    let Some(p) = game.player.as_ref().filter(|_| due) else { return };
    let (cx, cy, cz) = (p.position.x.floor() as i32, p.position.y.floor() as i32, p.position.z.floor() as i32);
    let mut found = Vec::new();
    for x in cx - h..=cx + h {
        for z in cz - h..=cz + h {
            if !game.world.loaded(x, z) {
                continue;
            }
            for y in cy - v..=cy + v {
                if !game.res.facts().is_air(game.world.block(x, y, z))
                    || !game.res.facts().is_air(game.world.block(x, y + 1, z))
                    || !full_block(game, x, y - 1, z)
                {
                    continue;
                }
                if let Some(always) = lo::danger(game.world.light(x, y, z)) {
                    found.push(([x, y, z], always));
                }
            }
        }
    }
    LIGHTS.with_borrow_mut(|(_, l)| *l = found);
}

/// Tunnel ESP: 1×2 tunnels around the player, every 40 ticks; only runs of `min_length` cells.
fn tunnels_tick(game: &Game<'_>) {
    use ::mors::core::modules::tunnel_esp as te;
    let (on, range, min_len) = runtime::with(|rt| {
        (
            rt.registry.is_on(te::ID),
            rt.registry.int(te::ID, "range") as i32,
            rt.registry.int(te::ID, "min_length") as usize,
        )
    });
    let due = TUNNELS.with_borrow_mut(|(t, c)| {
        *t += 1;
        if !on {
            c.clear();
        }
        on && *t % 40 == 1
    });
    let Some(p) = game.player.as_ref().filter(|_| due) else { return };
    let (cx, cy, cz) = (p.position.x.floor() as i32, p.position.y.floor() as i32, p.position.z.floor() as i32);
    let mut cells: HashMap<[i32; 3], bool> = HashMap::new();
    for x in cx - range..=cx + range {
        for z in cz - range..=cz + range {
            if !game.world.loaded(x, z) {
                continue;
            }
            for y in cy - 16..=cy + 16 {
                if !game.res.facts().is_air(game.world.block(x, y, z)) {
                    continue;
                }
                if let Some(along_x) = te::cell(&|dx, dy, dz| full_block(game, x + dx, y + dy, z + dz)) {
                    cells.insert([x, y, z], along_x);
                }
            }
        }
    }
    // Only runs long enough: count each cell's straight run along its axis.
    let found: Vec<[i32; 3]> = cells
        .iter()
        .filter(|&(c, &along_x)| {
            let step = if along_x { [1, 0, 0] } else { [0, 0, 1] };
            let run = |sign: i32| {
                (1..)
                    .take_while(|&i| {
                        cells.get(&[c[0] + step[0] * i * sign, c[1], c[2] + step[2] * i * sign]) == Some(&along_x)
                    })
                    .count()
            };
            1 + run(1) + run(-1) >= min_len
        })
        .map(|(c, _)| *c)
        .collect();
    TUNNELS.with_borrow_mut(|(_, c)| *c = found);
}

/// Trajectories: the held item's flight from the eye, to the first block or entity in its way.
fn trajectory(game: &Game<'_>, camera: [f64; 3]) -> Option<(Vec<[f64; 3]>, bool)> {
    let (on, own, always) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(trajectories::ID), r.bool(trajectories::ID, "own_speed"), r.bool(trajectories::ID, "always"))
    });
    let p = game.player.as_ref().filter(|_| on)?;
    let held = game.held()?.item.to_string();
    let draw = game.using.filter(|(slot, _)| *slot == game.selected).map(|(_, t)| t);
    let f = trajectories::flight(&held, draw, always)?;
    let own =
        if own { [p.velocity.x, if p.ground.on_ground { 0.0 } else { p.velocity.y }, p.velocity.z] } else { [0.0; 3] };
    let v = trajectories::launch(f, game.yaw, game.pitch, own);
    let start = [camera[0], camera[1] - 0.1, camera[2]];
    let me = p.entity_id;
    let world = game.mob_world_base(&[]);
    let mut entity = false;
    let mut steps = 0;
    let path = trajectories::path(start, v, f, 300, |from, to| {
        steps += 1;
        for k in 1..=4 {
            let t = f64::from(k) / 4.0;
            let at =
                [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t, from[2] + (to[2] - from[2]) * t];
            let (bx, by, bz) = (at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32);
            let solid = world.block_collision_boxes(bx, by, bz).iter().any(|b| {
                let (lo, hi) = (b.min_position(), b.max_position());
                at[0] >= lo.x && at[0] <= hi.x && at[1] >= lo.y && at[1] <= hi.y && at[2] >= lo.z && at[2] <= hi.z
            });
            if solid || at[1] < -128.0 {
                return Some(at);
            }
            if steps > 1 {
                let hit = game.mobs.iter().filter(|m| !m.removed && m.alive() && m.id as i32 != me).any(|m| {
                    let b = m.bounds();
                    let (lo, hi) = (b.min_position(), b.max_position());
                    at[0] >= lo.x - 0.3
                        && at[0] <= hi.x + 0.3
                        && at[1] >= lo.y - 0.3
                        && at[1] <= hi.y + 0.3
                        && at[2] >= lo.z - 0.3
                        && at[2] <= hi.z + 0.3
                });
                if hit {
                    entity = true;
                    return Some(at);
                }
            }
        }
        None
    });
    Some((path.0, entity))
}

/// A packet: Notifier's totem pops and deaths of other players.
pub(in crate::game) fn packet(game: &Game<'_>, packet: &horizon_protocol::packets::play::Clientbound) {
    crate::game::mors_looks::packet(packet);
    use horizon_protocol::packets::play::Clientbound as C;
    // New Chunks: a flowing liquid's update marks its chunk.
    let flowing = |state: u32| {
        game.pack
            .assets
            .registry
            .state(horizon_world::registry::BlockStateId(state))
            .is_some_and(|s| new_chunks::flowing(&s.name, s.properties.get("level").map(String::as_str)))
    };
    // True Sight: the invisible flag as the server has it.
    if let C::SetEntityData(d) = packet
        && let Some(flags) = d.values.iter().find_map(|(i, _, v)| match (i, v) {
            (0, horizon_protocol::entity_data::Value::Byte(b)) => Some(*b),
            _ => None,
        })
    {
        runtime::with(|rt| rt.modules.true_sight.flags(d.id as u32, flags));
    }
    // The server's answer to a use (Clutch waits for it before using a bucket again).
    if let C::BlockChangedAck(a) = packet {
        runtime::with(|rt| rt.modules.block_ack = Some(a.sequence));
    }
    // Break Indicators: the server's block breaking stages.
    if let C::BlockDestruction(b) = packet {
        let now = now_ms();
        runtime::with(|rt| rt.modules.break_indicators.update(b.id, b.pos, b.progress, now));
    }
    let dim = game.dim.id().to_owned();
    match packet {
        C::BlockUpdate(u) if flowing(u.state as u32) => {
            runtime::with(|rt| rt.modules.new_chunks.flowed(&dim, u.pos[0], u.pos[2]))
        }
        C::SectionBlocksUpdate(u) => {
            if u.changes.iter().any(|c| flowing((*c >> 12) as u32)) {
                runtime::with(|rt| rt.modules.new_chunks.flowed(&dim, u.section[0] * 16, u.section[2] * 16));
            }
        }
        _ => {}
    }
    let C::EntityEvent(e) = packet else { return };
    let own = game.player.as_ref().map(|p| p.entity_id);
    if Some(e.id) == own || !(e.event == 35 || e.event == 3) {
        return;
    }
    let Some(name) = game.remote_player_name(e.id as u32).map(str::to_owned) else { return };
    let uuid = game.remote_player_uuid(e.id as u32).map(|u| format!("{u:032x}"));
    runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(notifier::ID)
            || !r.bool(notifier::ID, "pops")
            || (!r.bool(notifier::ID, "friends") && r.is_friend(&name, uuid.as_deref()))
        {
            return;
        }
        let line =
            if e.event == 35 { Some(rt.modules.notifier.popped(&name)) } else { rt.modules.notifier.died(&name) };
        if let Some(line) = line {
            rt.registry.notify(::mors::core::NoticeKind::Warn, line);
        }
    });
}

/// Notifier's visual range: players coming into and leaving sight.
fn sight_tick(game: &Game<'_>, es: &[Entity], fresh: bool) {
    let names: Vec<String> = es.iter().filter(|e| e.class == Class::Player).filter_map(|e| e.name.clone()).collect();
    runtime::with(|rt| {
        if fresh {
            rt.modules.notifier.reset();
        }
        let (came, left) = rt.modules.notifier.sight(&names);
        let r = &rt.registry;
        if !r.is_on(notifier::ID) || !r.bool(notifier::ID, "range") {
            return;
        }
        let friends = r.bool(notifier::ID, "friends");
        let mut lines = Vec::new();
        for n in came.iter().filter(|n| friends || !r.is_friend(n, None)) {
            lines.push(::mors::core::lang::trf("{name} came into sight", &[("name", n)]));
        }
        if r.bool(notifier::ID, "leave") {
            for n in left.iter().filter(|n| friends || !r.is_friend(n, None)) {
                lines.push(::mors::core::lang::trf("{name} left sight", &[("name", n)]));
            }
        }
        for l in lines {
            rt.registry.notify(::mors::core::NoticeKind::Info, l);
        }
    });
    let _ = game;
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Breadcrumbs' trail and Logout Spots' players, each tick.
fn trails_tick(game: &Game<'_>, es: &[Entity]) {
    let Some(p) = game.player.as_ref() else { return };
    let dim = game.dim.id().to_owned();
    let at = [p.position.x, p.position.y + 0.1, p.position.z];
    let key = world_key(game);
    let fresh = LOGOUT_WORLD.with_borrow_mut(|w| {
        let fresh = *w != key;
        w.clone_from(&key);
        fresh
    });
    let seen: Vec<logout_spots::Seen> = es
        .iter()
        .filter(|e| {
            e.class == Class::Player && e.uuid.is_some_and(|u| crate::game::remote::mors_watch::listed(game, u))
        })
        .filter_map(|e| {
            Some(logout_spots::Seen { uuid: e.uuid?, name: e.name.clone()?, min: e.min, max: e.max, health: e.health })
        })
        .collect();
    // Called inside `runtime::with` below: it must not take the runtime again.
    let listed = |u: u128| crate::game::remote::mors_watch::listed(game, u);
    let now = now_ms();
    sight_tick(game, es, fresh);
    runtime::with(|rt| {
        let (spacing, max) =
            (rt.registry.float(breadcrumbs::ID, "spacing"), rt.registry.int(breadcrumbs::ID, "max") as usize);
        if rt.registry.is_on(breadcrumbs::ID) {
            rt.modules.trail.step(&dim, at, spacing, max);
        }
        if fresh {
            rt.modules.logouts.reset();
            rt.modules.new_chunks.reset();
        }
        let gone = rt.modules.logouts.step(&dim, &seen, listed, now);
        if rt.registry.is_on(logout_spots::ID) && rt.registry.bool(logout_spots::ID, "notify") {
            for name in gone {
                rt.registry.notify(
                    ::mors::core::NoticeKind::Info,
                    ::mors::core::lang::trf("{name} logged out", &[("name", &name)]),
                );
            }
        }
    });
}

/// A beam's core and glow half-widths, in blocks.
const CORE: f64 = 0.1;
const GLOW_WIDTH: f64 = 0.25;

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Every living entity the client knows but the player, `partial` ticks past the last tick.
pub(in crate::game) fn entities(game: &Game<'_>, partial: f64) -> Vec<Entity> {
    if game.player.is_none() {
        return Vec::new();
    }
    let own = game.player.as_ref().map(|p| p.entity_id);
    game.mobs
        .iter()
        .filter(|m| !m.removed && Some(m.id as i32) != own.map(|o| o as i32) && !is_bot(game, m.id))
        .map(|m| {
            let b = m.bounds();
            let (lo, hi) = (b.min_position(), b.max_position());
            let d = [
                lerp(m.previous.x, m.position.x, partial) - m.position.x,
                lerp(m.previous.y, m.position.y, partial) - m.position.y,
                lerp(m.previous.z, m.position.z, partial) - m.position.z,
            ];
            let name = game.remote_player_name(m.id).map(str::to_owned);
            let player = name.is_some() || m.kind.id == "minecraft:player";
            let tab = game.remote_player_uuid(m.id).and_then(|u| crate::game::remote::mors_watch::tab(game, u));
            Entity {
                id: m.id,
                class: Class::of(player, &m.kind.category),
                kind: m.kind.id.to_string(),
                name,
                uuid: game.remote_player_uuid(m.id),
                position: [m.position.x + d[0], m.position.y + d[1], m.position.z + d[2]],
                min: [lo.x + d[0], lo.y + d[1], lo.z + d[2]],
                max: [hi.x + d[0], hi.y + d[1], hi.z + d[2]],
                health: m.health,
                max_health: m.kind.max_health,
                invisible: really_invisible(m),
                spectator: m.extra.spectator,
                alive: m.alive(),
                ping: tab.map(|t| t.0),
                gamemode: tab.map(|t| t.1),
            }
        })
        .collect()
}

fn view(game: &Game<'_>) -> Option<View> {
    let c = game.native_camera_frame.as_ref()?;
    Some(View { camera: c.position, yaw: c.yaw, pitch: c.pitch, view: c.view, projection: c.projection })
}

/// Storage ESP's containers in loaded chunks within range, and chest and hopper minecarts.
fn storages(game: &Game<'_>) -> Vec<storage_esp::Storage> {
    let (on, carts, range) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(storage_esp::ID), r.bool(storage_esp::ID, "carts"), r.float(storage_esp::ID, "range"))
    });
    let Some(p) = game.player.as_ref().filter(|_| on) else { return Vec::new() };
    let me = [p.position.x, p.position.y, p.position.z];
    let near = |c: [f64; 3]| (c[0] - me[0]).powi(2) + (c[1] - me[1]).powi(2) + (c[2] - me[2]).powi(2) <= range * range;
    let registry = &game.pack.assets.registry;
    let mut out = Vec::new();
    runtime::with(|rt| {
        for (&(x, y, z), _) in game.world.block_entities.iter() {
            if !near([f64::from(x), f64::from(y), f64::from(z)]) {
                continue;
            }
            let Some(state) = registry.state(game.world.block(x, y, z)) else { continue };
            if storage_esp::wanted(&rt.registry, &state.name) {
                out.push(storage_esp::Storage::block(&state.name, [x, y, z]));
            }
        }
    });
    if carts {
        for c in game.carts.iter() {
            let id = match c.kind {
                crate::game::minecarts::CartKind::Chest => "minecraft:chest_minecart",
                crate::game::minecarts::CartKind::Hopper => "minecraft:hopper_minecart",
                _ => continue,
            };
            let at = [c.position.x, c.position.y, c.position.z];
            if near(at) {
                out.push(storage_esp::Storage {
                    id: id.into(),
                    min: [at[0] - 0.49, at[1], at[2] - 0.49],
                    max: [at[0] + 0.49, at[1] + 0.7, at[2] + 0.49],
                });
            }
        }
    }
    out
}

/// Block ESP's scan: its list, the list's entry by block state, and per chunk the sections'
/// stamps (identity, write count) when it was read and what it held then.
struct BlockScan {
    list: Vec<String>,
    table: Arc<[u16]>,
    chunks: HashMap<(i32, i32), (Vec<(u64, u32)>, Vec<block_esp::Hit>)>,
}

/// Chunks read again at most per tick (nearest first): a new, changed or rescanned list's.
const SCANS_PER_TICK: usize = 6;
/// Hits kept per chunk at most: a chunk made of the block isn't drawn whole.
const PER_CHUNK: usize = 2048;

/// Block ESP's boxes: chunks around the player read as they come or change.
fn blocks(game: &Game<'_>) -> Vec<block_esp::Found> {
    let (on, list, range, max, join) = runtime::with(|rt| {
        let r = &rt.registry;
        let id = block_esp::ID;
        (
            r.is_on(id),
            r.list(id, "blocks").to_vec(),
            r.float(id, "range"),
            r.int(id, "max").max(1) as usize,
            r.bool(id, "join"),
        )
    });
    let Some(p) = game.player.as_ref().filter(|_| on && !list.is_empty()) else {
        BLOCKS.with_borrow_mut(|b| *b = None);
        return Vec::new();
    };
    BLOCKS.with_borrow_mut(|cache| {
        if cache.as_ref().is_none_or(|c| c.list != list) {
            let registry = &game.pack.assets.registry;
            let table = (0..registry.len())
                .map(|i| {
                    registry
                        .state(horizon_world::registry::BlockStateId(i as u32))
                        .map_or(0, |s| block_esp::kind_of(&list, &s.name))
                })
                .collect();
            *cache = Some(BlockScan { list, table, chunks: HashMap::new() });
        }
        let Some(c) = cache.as_mut() else { return Vec::new() };
        let me = [p.position.x, p.position.y, p.position.z];
        let (px, pz) = ((me[0].floor() as i32) >> 4, (me[2].floor() as i32) >> 4);
        let reach = (range / 16.0).ceil() as i32 + 1;
        let chunks = &game.world.chunks;
        c.chunks.retain(|&(x, z), _| {
            (x - px).abs() <= reach && (z - pz).abs() <= reach && chunks.get_chunk(x, z).is_some()
        });
        let mut budget = SCANS_PER_TICK;
        'rings: for ring in 0..=reach {
            for dx in -ring..=ring {
                for dz in -ring..=ring {
                    if dx.abs().max(dz.abs()) != ring {
                        continue;
                    }
                    let (x, z) = (px + dx, pz + dz);
                    let Some(chunk) = chunks.get_chunk(x, z) else { continue };
                    let stamps: Vec<(u64, u32)> = chunk.sections.iter().map(|s| s.blocks.stamp()).collect();
                    if c.chunks.get(&(x, z)).is_some_and(|(s, _)| *s == stamps) {
                        continue;
                    }
                    if budget == 0 {
                        break 'rings;
                    }
                    budget -= 1;
                    let table = &c.table;
                    let kind = |s: horizon_world::registry::BlockStateId| table.get(s.0 as usize).copied().unwrap_or(0);
                    let mut hits: Vec<block_esp::Hit> = chunk
                        .blocks_where(|s| kind(s) != 0)
                        .into_iter()
                        .take(PER_CHUNK)
                        .map(|b| block_esp::Hit {
                            kind: kind(chunk.block(b.x & 15, b.y, b.z & 15)),
                            pos: [b.x, b.y, b.z],
                        })
                        .collect();
                    hits.retain(|h| h.kind != 0);
                    c.chunks.insert((x, z), (stamps, hits));
                }
            }
        }
        let all: Vec<block_esp::Hit> = c.chunks.values().flat_map(|(_, h)| h.iter().copied()).collect();
        block_esp::boxes(&all, me, range, max, join)
    })
}

/// Waypoints' file for this world: a single player save by its folder, a server by its address.
fn world_key(game: &Game<'_>) -> Option<String> {
    let raw = match (&game.integrated, game.remote.as_ref()) {
        (Some(server), _) => format!("sp-{}", server.save_folder),
        (None, Some(r)) => format!("mp-{}", r.session.address),
        _ => return None,
    };
    Some(raw.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect())
}

fn waypoints_file(game: &Game<'_>, key: &str) -> std::path::PathBuf {
    game.native_data_dir(::mors::ID).join("waypoints").join(format!("{key}.txt"))
}

fn save_waypoints(game: &Game<'_>, key: &str, text: &str) {
    let path = waypoints_file(game, key);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let partial = path.with_extension("partial");
    if std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, &path)).is_err() {
        log::warn!("Mors: waypoints not saved to {}", path.display());
    }
}

/// Each tick: the book of this world (saved and swapped on a change of world), a death point.
fn waypoints_tick(game: &Game<'_>) {
    let key = world_key(game);
    let changed = runtime::with(|rt| rt.modules.waypoints.world != key);
    if changed {
        let old = runtime::with(|rt| {
            let w = &mut rt.modules.waypoints;
            w.world.take().filter(|_| w.book.dirty).map(|k| (k, w.book.format()))
        });
        if let Some((k, text)) = old {
            save_waypoints(game, &k, &text);
        }
        let book = key
            .as_ref()
            .and_then(|k| std::fs::read_to_string(waypoints_file(game, k)).ok())
            .map_or_else(Default::default, |t| waypoints::Book::parse(&t));
        runtime::with(|rt| {
            let w = &mut rt.modules.waypoints;
            w.world = key.clone();
            w.book = book;
            w.was_dead = false;
        });
    }
    let Some(key) = key else { return };
    let dead = game.screen == crate::game::Screen::Dead;
    let at = game
        .player
        .as_ref()
        .map(|p| [p.position.x.floor() as i32, p.position.y.floor() as i32, p.position.z.floor() as i32]);
    let dim = game.dim.id().to_owned();
    let text = runtime::with(|rt| {
        let keep = rt.registry.int(waypoints::ID, "deaths").max(0) as usize;
        let on = rt.registry.is_on(waypoints::ID);
        let w = &mut rt.modules.waypoints;
        if dead
            && !w.was_dead
            && on
            && let Some(at) = at
        {
            w.book.died(at, &dim, keep, 0xff4040ff);
        }
        w.was_dead = dead;
        std::mem::take(&mut w.book.dirty).then(|| w.book.format())
    });
    if let Some(text) = text {
        save_waypoints(game, &key, &text);
    }
}

/// `.wp ...`: the lines for chat.
pub(in crate::game) fn waypoint_command(game: &Game<'_>, rest: &[&str]) -> Vec<String> {
    let Some(p) = game.player.as_ref().filter(|_| world_key(game).is_some()) else {
        return vec![::mors::core::lang::tr("Not in a world.").into_owned()];
    };
    let pos = [p.position.x.floor() as i32, p.position.y.floor() as i32, p.position.z.floor() as i32];
    let dim = game.dim.id().to_owned();
    runtime::with(|rt| {
        let color = rt.registry.color(waypoints::ID, "color");
        let here = waypoints::Here { pos, dim: &dim };
        rt.modules.waypoints.book.command(rest, &here, color).unwrap_or_else(|e| vec![e])
    })
}

/// Each tick: which entities glow, and in what colour; Storage ESP's containers.
pub(in crate::game) fn tick(game: &Game<'_>) {
    let found = storages(game);
    STORAGE.with_borrow_mut(|s| *s = found);
    let found = blocks(game);
    FOUND.with_borrow_mut(|f| *f = found);
    waypoints_tick(game);
    trails_tick(game, &entities(game, 1.0));
    holes_tick(game);
    plates_tick(game);
    markers_tick(game);
    voids_tick(game);
    lights_tick(game);
    tunnels_tick(game);
    stashes_tick(game);
    damage_tick(game);
    let Some(eye) = view(game).map(|v| v.camera) else {
        GLOW.with_borrow_mut(HashMap::clear);
        CHAMS.with_borrow_mut(HashMap::clear);
        return;
    };
    let es = entities(game, 1.0);
    let me = game.player.as_ref().map(|p| p.entity_id as u32);
    let (glow, chams): (HashMap<u32, u32>, HashMap<u32, u32>) = runtime::with(|rt| {
        if rt.registry.is_on(::mors::core::modules::hide::ID) {
            return (HashMap::new(), HashMap::new());
        }
        let glow = es.iter().filter_map(|e| esp::outline(&rt.registry, e, eye).map(|c| (e.id, c))).collect();
        let chams = es
            .iter()
            .filter(|e| Some(e.id) != me)
            .filter_map(|e| ::mors::core::modules::chams::see_through(&rt.registry, e, eye).map(|c| (e.id, c)))
            .collect();
        (glow, chams)
    });
    GLOW.with_borrow_mut(|g| *g = glow);
    CHAMS.with_borrow_mut(|c| *c = chams);
}

/// Chams: the colour the game draws entity `id` in over everything, if any.
pub(in crate::game) fn chams(id: u32) -> Option<u32> {
    CHAMS.with_borrow(|c| c.get(&id).copied())
}

/// The game asks an entity's outline colour: ESP's glow wins over none.
pub(in crate::game) fn outline(entity_id: u32, outline: &mut Option<u32>) {
    if outline.is_none() {
        *outline = GLOW
            .with_borrow(|g| g.get(&entity_id).copied())
            .or_else(|| crate::game::remote::mors_seed_esp::outline(entity_id));
    }
}

/// One stage of a world view: at `AfterLevel`, the modules' scene.
pub(in crate::game) fn stage(game: &Game<'_>, stage: mod_api::RenderLevelStage, draw: &mut WorldGeometry) {
    if stage == mod_api::RenderLevelStage::AfterSky {
        sky(game, draw);
        return;
    }
    if stage != mod_api::RenderLevelStage::AfterLevel {
        return;
    }
    let Some(view) = view(game) else { return };
    let partial = game.native_camera_frame.as_ref().map_or(1.0, |c| f64::from(c.partial_tick));
    let es = entities(game, partial);
    let dropped: Vec<item_esp::Dropped> = game
        .dropped
        .iter()
        .map(|d| item_esp::Dropped {
            position: [
                lerp(d.previous.x, d.position.x, partial),
                lerp(d.previous.y, d.position.y, partial),
                lerp(d.previous.z, d.position.z, partial),
            ],
            item: d.stack.item.to_string(),
            count: d.stack.count,
        })
        .collect();
    let dim = game.dim.id().to_owned();
    let now = now_ms();
    let flight = trajectory(game, view.camera);
    let aimed = game.pick().map(|h| h.pos);
    let mut scene = Scene::default();
    let protect = ::mors::protected();
    let city = runtime::with(|rt| {
        use ::mors::core::modules::city_esp as ce;
        rt.registry.is_on(ce::ID).then(|| (rt.registry.float(ce::ID, "range"), rt.registry.bool(ce::ID, "mobs")))
    })
    .and_then(|(range, mobs)| crate::game::remote::mors_dig::city_sides(game, range, range, mobs).first().copied());
    let rebreak = runtime::with(|rt| rt.modules.instant_rebreak.pos)
        .filter(|p| !game.res.facts().is_air(game.world.block(p[0], p[1], p[2])));
    let tnts: Vec<([f64; 3], u32)> = game
        .tnts
        .iter()
        .map(|t| {
            (
                [
                    lerp(t.previous.x, t.position.x, partial),
                    lerp(t.previous.y, t.position.y, partial),
                    lerp(t.previous.z, t.position.z, partial),
                ],
                t.fuse.max(0) as u32,
            )
        })
        .collect();
    runtime::with(|rt| {
        let r = &rt.registry;
        if r.panicked() || r.is_on(::mors::core::modules::hide::ID) {
            return;
        }
        esp::draw(r, &es, view.camera, &mut scene);
        tracers::draw(r, &es, &view, &mut scene);
        STORAGE.with_borrow(|s| storage_esp::draw(r, s, &view, &mut scene));
        FOUND.with_borrow(|f| block_esp::draw(r, f, &view, &mut scene));
        ::mors::core::modules::tp_aura::draw(r, &rt.modules.tp_aura, &mut scene);
        waypoints::draw(r, &rt.modules.waypoints.book, game.dim.id(), &view, &mut scene);
        match &protect {
            Some(p) => {
                let mut named = es.clone();
                for e in &mut named {
                    if let Some(n) = e.name.as_deref().and_then(|n| ::mors::core::modules::name_protect::replace(n, p))
                    {
                        e.name = Some(n);
                    }
                }
                nametags::draw(r, &named, view.camera, &mut scene);
            }
            None => nametags::draw(r, &es, view.camera, &mut scene),
        }
        item_esp::draw(r, &dropped, view.camera, &mut scene);
        tnt_timer::draw(r, &tnts, view.camera, &mut scene);
        ::mors::core::modules::damage_particles::draw(r, &rt.modules.damage_particles, view.camera, now, &mut scene);
        ::mors::core::modules::break_indicators::draw(r, &rt.modules.break_indicators, &mut scene);
        ::mors::core::modules::packet_mine::draw(r, &rt.modules.packet_mine, &mut scene);
        breadcrumbs::draw(r, &rt.modules.trail, &mut scene);
        logout_spots::draw(r, &rt.modules.logouts, &dim, now, &mut scene);
        if let Some((points, hit)) = &flight {
            trajectories::draw(r, points, *hit, &mut scene);
        }
        HOLES.with_borrow(|(_, h)| hole_esp::draw(r, h, &mut scene));
        ::mors::core::modules::city_esp::draw(r, city, &mut scene);
        PLATES.with_borrow(|(_, p)| ::mors::core::modules::bed_plates::draw(r, p, &mut scene));
        ::mors::core::modules::marker::draw(r, &rt.modules.markers, &dim, &mut scene);
        ::mors::core::modules::instant_rebreak::draw(r, rebreak, &mut scene);
        VOIDS.with_borrow(|(_, v)| void_esp::draw(r, v, &mut scene));
        LIGHTS.with_borrow(|(_, l)| ::mors::core::modules::light_overlay::draw(r, l, &mut scene));
        TUNNELS.with_borrow(|(_, t)| ::mors::core::modules::tunnel_esp::draw(r, t, &mut scene));
        block_outline::draw(r, aimed, &mut scene);
        if let Some(p) = game.player.as_ref() {
            let layout = game.world.layout();
            let eye = claim_draw::Eye {
                camera: view.camera,
                feet: p.position.y,
                // Past the loaded world, and inside the far plane.
                reach: f64::from(game.settings.render_distance.max(2)) * 48.0,
                heights: [f64::from(layout.min_y()), f64::from(layout.max_y())],
            };
            claim_draw::draw(r, &rt.modules.claim_esp, &dim, eye, &mut scene);
        }
        if let Some(p) = game.player.as_ref() {
            new_chunks::draw(r, &rt.modules.new_chunks, &dim, [p.position.x, p.position.y, p.position.z], &mut scene);
        }
    });
    crate::game::mors_looks::scene(&es, view.camera, &mut scene);
    crate::game::remote::mors_seed_esp::scene(game, &view, &mut scene);
    crate::game::remote::mors_seed_ores::scene(&mut scene);
    crate::game::remote::mors_stealth::hearing_shapes(game, &mut scene);
    crate::game::remote::mors_tunnel::scene(game, &mut scene);
    sprites(game, &scene.sprites, draw);
    panels(game, &scene.panels, draw);
    let mut lines = Vec::new();
    let mut quads = Vec::new();
    for d in &scene.shapes {
        let depth = if d.through_walls { WorldDepth::ThroughWalls } else { WorldDepth::Tested };
        match &d.shape {
            Shape::Line { from, to, color, width } => lines.push(WorldLine::new(*from, *to, *color, *width, depth)),
            Shape::Outline { min, max, color, width } => {
                for (a, b) in box_edges(*min, *max) {
                    lines.push(WorldLine::new(a, b, *color, *width, depth));
                }
            }
            Shape::Fill { min, max, color } => {
                for corners in box_faces(*min, *max) {
                    quads.push(WorldQuad::new(corners, *color, depth));
                }
            }
            Shape::Quad { corners, color } => quads.push(WorldQuad::new(*corners, *color, depth)),
            Shape::Beam { base, height, color } => {
                let alpha = (color >> 24) & 0xFF;
                let core = (color & 0x00FF_FFFF) | (alpha.max(1) << 24);
                let glow = (color & 0x00FF_FFFF) | ((alpha / 4).max(1) << 24);
                for (half, c) in [(CORE, core), (GLOW_WIDTH, glow)] {
                    let min = [base[0] - half, base[1], base[2] - half];
                    let max = [base[0] + half, base[1] + height, base[2] + half];
                    for corners in box_faces(min, max).into_iter().take(4) {
                        quads.push(WorldQuad::new(corners, c, depth));
                    }
                }
            }
        }
    }
    submit(&lines, &mut |part| draw.lines(part).is_ok());
    submit(&quads, &mut |part| draw.quads(part).is_ok());
    if !runtime::with(|rt| rt.registry.is_on(::mors::core::modules::hide::ID)) {
        owner_labels(game, partial, &mut scene);
    }
    LABELS.with_borrow_mut(|l| *l = (scene.labels, Some(view)));
}

/// Skybox: its box round the eye, before the terrain.
fn sky(game: &Game<'_>, draw: &mut WorldGeometry) {
    let Some(view) = view(game) else { return };
    let dim = game.dim.id().to_owned();
    let Some((look, color, uv)) = runtime::with(|rt| ::mors::core::modules::skybox::sky(&rt.registry, &dim)) else {
        return;
    };
    let Ok(id) = mod_api::Identifier::parse(look.id()) else { return };
    let Ok(slot) = game.pack.render.render_pipeline(&id).and_then(|h| game.pack.render.mod_pipelines.slot(h)) else {
        return;
    };
    let quads: Vec<mod_api::PipelineQuad> = ::mors::core::modules::skybox::faces(view.camera)
        .into_iter()
        .map(|corners| mod_api::PipelineQuad::new(corners, [uv; 4], color))
        .collect();
    let _ = draw.pipeline_quads(slot, &quads);
}

/// The sprites, each look through its own pipeline (registered in lib.rs). One the game could
/// not build (an old GPU refusing a shader) draws nothing, and says so once.
fn sprites(game: &Game<'_>, sprites: &[::mors::core::scene::Sprite], draw: &mut WorldGeometry) {
    use ::mors::core::scene::Look;
    if sprites.is_empty() {
        return;
    }
    for look in Look::ALL {
        let quads: Vec<mod_api::PipelineQuad> = sprites
            .iter()
            .filter(|s| s.look == look)
            .map(|s| {
                let r = s.reach;
                mod_api::PipelineQuad::new(s.corners, [[-r, -r], [-r, r], [r, r], [r, -r]], s.color)
            })
            .collect();
        if quads.is_empty() {
            continue;
        }
        let Ok(id) = mod_api::Identifier::parse(look.id()) else { continue };
        let slot = game.pack.render.render_pipeline(&id).and_then(|h| game.pack.render.mod_pipelines.slot(h));
        match slot {
            Ok(slot) => submit(&quads, &mut |part| draw.pipeline_quads(slot, part).is_ok()),
            Err(e) => {
                thread_local!(static SAID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
                if !SAID.replace(true) {
                    eprintln!("Mors: the pipeline {} is not there: {e:?}", look.id());
                }
            }
        }
    }
}

/// The grids, through Claim ESP's shader: one pipeline where walls hide them, one through them.
fn panels(game: &Game<'_>, panels: &[::mors::core::scene::Panel], draw: &mut WorldGeometry) {
    use ::mors::core::scene::Panel;
    for (through, name) in [(true, Panel::THROUGH_PIPELINE), (false, Panel::PIPELINE)] {
        let quads: Vec<mod_api::PipelineQuad> = panels
            .iter()
            .filter(|p| p.through_walls == through)
            .map(|p| mod_api::PipelineQuad::new(p.corners, p.uv, p.color))
            .collect();
        if quads.is_empty() {
            continue;
        }
        let Ok(id) = mod_api::Identifier::parse(name) else { continue };
        let slot = game.pack.render.render_pipeline(&id).and_then(|h| game.pack.render.mod_pipelines.slot(h));
        match slot {
            Ok(slot) => submit(&quads, &mut |part| draw.pipeline_quads(slot, part).is_ok()),
            Err(e) => {
                thread_local!(static SAID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
                if !SAID.replace(true) {
                    eprintln!("Mors: the pipeline {name} is not there: {e:?}");
                }
            }
        }
    }
}

/// A batch over the view's room is refused whole: halves are tried before giving up.
fn submit<T>(items: &[T], put: &mut dyn FnMut(&[T]) -> bool) {
    if items.is_empty() || put(items) || items.len() == 1 {
        return;
    }
    let (a, b) = items.split_at(items.len() / 2);
    submit(a, put);
    submit(b, put);
}

/// The last view's labels at their points on the screen.
pub(in crate::game) fn labels(game: &Game<'_>, batch: &mut HudBatch) {
    LABELS.with_borrow(|(labels, view)| {
        let Some(view) = view else { return };
        for l in labels {
            let Some([x, y]) = view.project(l.at) else { continue };
            if !(-1.0..=1.0).contains(&x) || !(-1.0..=1.0).contains(&y) {
                continue;
            }
            let widths: Vec<f32> = l.lines.iter().map(|(t, _)| game.native_text_width(batch, t)).collect();
            let w: f32 = widths.iter().sum();
            let sx = ((x as f32 + 1.0) / 2.0 * batch.width - w / 2.0).round();
            let sy = ((1.0 - y as f32) / 2.0 * batch.height - 4.0).round();
            if l.background {
                game.native_fill(batch, [sx - 2.0, sy - 1.0, w + 4.0, 10.0], 0x6000_0000);
            }
            let mut cx = sx;
            for ((text, color), tw) in l.lines.iter().zip(&widths) {
                game.native_text(batch, text, [cx, sy], *color, false);
                cx += tw;
            }
        }
    });
}

/// Whether a mob is invisible, True Sight's showing aside.
pub(in crate::game) fn really_invisible(m: &horizon_client::mobs::Mob) -> bool {
    let combined = runtime::try_with(|rt| rt.modules.combine_mobs.hidden.contains(&m.id)) == Some(true);
    (m.invisible && !combined)
        || m.has_effect("minecraft:invisibility")
        || runtime::try_with(|rt| rt.modules.true_sight.is_hidden(m.id)) == Some(true)
}

/// Combine Mobs, each frame after True Sight: a pile's others hidden, those no longer in one given
/// back their own visibility (the server's, which True Sight may clear again next frame).
pub(in crate::game) fn combine_mobs_frame(game: &mut Game<'_>) {
    use ::mors::core::modules::combine_mobs as cm;
    let Some((on, stands, before)) = runtime::try_with(|rt| {
        let r = &rt.registry;
        (r.is_on(cm::ID) && !r.panicked(), r.bool(cm::ID, "stands"), rt.modules.combine_mobs.hidden.clone())
    }) else {
        return;
    };
    if !on && before.is_empty() {
        return;
    }
    let (shown, hidden) = if on {
        let mobs: Vec<cm::Mob<'_>> = game
            .mobs
            .iter()
            .filter(|m| !m.removed && m.alive())
            .map(|m| cm::Mob {
                id: m.id,
                kind: &m.kind.id,
                baby: m.extra.age < 0,
                block: [m.position.x.floor() as i32, m.position.y.floor() as i32, m.position.z.floor() as i32],
            })
            .collect();
        cm::group(&mobs, stands)
    } else {
        Default::default()
    };
    let mut hide = Vec::new();
    let mut back = Vec::new();
    for (i, m) in game.mobs.iter().enumerate() {
        if hidden.contains(&m.id) {
            if !m.invisible {
                hide.push(i);
            }
        } else if before.contains(&m.id) {
            back.push((i, m.id));
        }
    }
    for i in hide {
        game.mobs.update(i, |m| m.invisible = true);
    }
    for (i, id) in back {
        let server = runtime::try_with(|rt| rt.modules.true_sight.is_hidden(id)) == Some(true);
        game.mobs.update(i, |m| m.invisible = server);
    }
    runtime::try_with(|rt| {
        rt.modules.combine_mobs.hidden = hidden;
        rt.modules.combine_mobs.shown = shown;
    });
}

/// True Sight, each frame before the draw: the invisible flag cleared on the mobs it shows, and
/// set back on those it no longer shows.
pub(in crate::game) fn true_sight_frame(game: &mut Game<'_>) {
    use ::mors::core::modules::true_sight as ts;
    let Some((on, players, mobs)) = runtime::try_with(|rt| {
        let r = &rt.registry;
        (r.is_on(ts::ID) && !r.panicked(), r.bool(ts::ID, "players"), r.bool(ts::ID, "mobs"))
    }) else {
        return;
    };
    let Some(hidden) = runtime::try_with(|rt| rt.modules.true_sight.hidden.clone()) else { return };
    if !on && hidden.is_empty() {
        return;
    }
    let mut seen = Vec::new();
    let mut give_back = Vec::new();
    for (i, m) in game.mobs.iter().enumerate() {
        let wanted = on && if m.kind.id == "minecraft:player" { players } else { mobs };
        if m.invisible && wanted {
            seen.push((i, m.id));
        } else if !m.invisible && !wanted && hidden.contains(&m.id) {
            give_back.push(i);
        }
    }
    for &(i, _) in &seen {
        game.mobs.update(i, |m| m.invisible = false);
    }
    for i in give_back {
        game.mobs.update(i, |m| m.invisible = true);
    }
    if !seen.is_empty() {
        runtime::try_with(|rt| rt.modules.true_sight.hidden.extend(seen.iter().map(|s| s.1)));
    }
}

/// Damage Particles: each tick's healths against the last; Break Indicators' stale breaks.
fn damage_tick(game: &Game<'_>) {
    use ::mors::core::modules::damage_particles as dp;
    let (on, heals, duration) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(dp::ID) && !r.panicked(), r.bool(dp::ID, "heals"), (r.float(dp::ID, "duration") * 1000.0) as u64)
    });
    let seen: Vec<(u32, f32, [f64; 3])> = if on {
        entities(game, 1.0)
            .iter()
            .filter(|e| e.alive || e.health <= 0.0)
            .map(|e| (e.id, e.health, [e.position[0], e.max[1], e.position[2]]))
            .collect()
    } else {
        Vec::new()
    };
    let now = now_ms();
    runtime::with(|rt| {
        rt.modules.damage_particles.tick(&seen, on, heals, now, duration);
        rt.modules.break_indicators.expire(now);
    });
}
