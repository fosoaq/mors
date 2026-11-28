// The world for modules, the game side: entity snapshots, the frame's scene drawn into the view,
// its labels on the HUD, and ESP's glow. Added as `game::mors_world`.
use crate::game::Game;
use ::mors::core::modules::{block_esp, breadcrumbs, esp, item_esp, logout_spots, nametags, storage_esp, tracers, waypoints};
use ::mors::core::runtime;
use ::mors::core::scene::{box_edges, box_faces, Label, Scene, Shape};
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
    /// The world Logout Spots last saw (its spots belong to it).
    static LOGOUT_WORLD: RefCell<Option<String>> = const { RefCell::new(None) };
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
        .filter(|e| e.class == Class::Player)
        .filter_map(|e| Some(logout_spots::Seen { uuid: e.uuid?, name: e.name.clone()?, min: e.min, max: e.max, health: e.health }))
        .collect();
    let listed = |u: u128| crate::game::remote::mors_watch::tab(game, u).is_some();
    let now = now_ms();
    runtime::with(|rt| {
        let (spacing, max) = (rt.registry.float(breadcrumbs::ID, "spacing"), rt.registry.int(breadcrumbs::ID, "max") as usize);
        if rt.registry.is_on(breadcrumbs::ID) {
            rt.modules.trail.step(&dim, at, spacing, max);
        }
        if fresh {
            rt.modules.logouts.reset();
        }
        let gone = rt.modules.logouts.step(&dim, &seen, listed, now);
        if rt.registry.is_on(logout_spots::ID) && rt.registry.bool(logout_spots::ID, "notify") {
            for name in gone {
                rt.registry.notify(::mors::core::NoticeKind::Info, format!("{name} logged out"));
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
        .filter(|m| !m.removed && Some(m.id as i32) != own.map(|o| o as i32))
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
                invisible: m.invisible || m.has_effect("minecraft:invisibility"),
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
    let registry = game.pack.assets.registry;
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
                out.push(storage_esp::Storage { id: id.into(), min: [at[0] - 0.49, at[1], at[2] - 0.49], max: [at[0] + 0.49, at[1] + 0.7, at[2] + 0.49] });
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
        (r.is_on(id), r.list(id, "blocks").to_vec(), r.float(id, "range"), r.int(id, "max").max(1) as usize, r.bool(id, "join"))
    });
    let Some(p) = game.player.as_ref().filter(|_| on && !list.is_empty()) else {
        BLOCKS.with_borrow_mut(|b| *b = None);
        return Vec::new();
    };
    BLOCKS.with_borrow_mut(|cache| {
        if cache.as_ref().is_none_or(|c| c.list != list) {
            let registry = game.pack.assets.registry;
            let table = (0..registry.len())
                .map(|i| registry.state(horizon_world::registry::BlockStateId(i as u32)).map_or(0, |s| block_esp::kind_of(&list, &s.name)))
                .collect();
            *cache = Some(BlockScan { list, table, chunks: HashMap::new() });
        }
        let Some(c) = cache.as_mut() else { return Vec::new() };
        let me = [p.position.x, p.position.y, p.position.z];
        let (px, pz) = ((me[0].floor() as i32) >> 4, (me[2].floor() as i32) >> 4);
        let reach = (range / 16.0).ceil() as i32 + 1;
        let chunks = &game.world.chunks;
        c.chunks.retain(|&(x, z), _| (x - px).abs() <= reach && (z - pz).abs() <= reach && chunks.get_chunk(x, z).is_some());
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
                        .map(|b| block_esp::Hit { kind: kind(chunk.block(b.x & 15, b.y, b.z & 15)), pos: [b.x, b.y, b.z] })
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
        let book = key.as_ref().and_then(|k| std::fs::read_to_string(waypoints_file(game, k)).ok()).map_or_else(Default::default, |t| waypoints::Book::parse(&t));
        runtime::with(|rt| {
            let w = &mut rt.modules.waypoints;
            w.world = key.clone();
            w.book = book;
            w.was_dead = false;
        });
    }
    let Some(key) = key else { return };
    let dead = game.screen == crate::game::Screen::Dead;
    let at = game.player.as_ref().map(|p| [p.position.x.floor() as i32, p.position.y.floor() as i32, p.position.z.floor() as i32]);
    let dim = game.dim.id().to_owned();
    let text = runtime::with(|rt| {
        let keep = rt.registry.int(waypoints::ID, "deaths").max(0) as usize;
        let on = rt.registry.is_on(waypoints::ID);
        let w = &mut rt.modules.waypoints;
        if dead && !w.was_dead && on && let Some(at) = at {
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
    let Some(p) = game.player.as_ref().filter(|_| world_key(game).is_some()) else { return vec!["Not in a world.".into()] };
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
    let Some(eye) = view(game).map(|v| v.camera) else {
        GLOW.with_borrow_mut(HashMap::clear);
        return;
    };
    let es = entities(game, 1.0);
    let glow: HashMap<u32, u32> =
        runtime::with(|rt| es.iter().filter_map(|e| esp::outline(&rt.registry, e, eye).map(|c| (e.id, c))).collect());
    GLOW.with_borrow_mut(|g| *g = glow);
}

/// The game asks an entity's outline colour: ESP's glow wins over none.
pub(in crate::game) fn outline(entity_id: u32, outline: &mut Option<u32>) {
    if outline.is_none() {
        *outline = GLOW.with_borrow(|g| g.get(&entity_id).copied());
    }
}

/// One stage of a world view: at `AfterLevel`, the modules' scene.
pub(in crate::game) fn stage(game: &Game<'_>, stage: mod_api::RenderLevelStage, draw: &mut WorldGeometry) {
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
            position: [lerp(d.previous.x, d.position.x, partial), lerp(d.previous.y, d.position.y, partial), lerp(d.previous.z, d.position.z, partial)],
            item: d.stack.item.to_string(),
            count: d.stack.count,
        })
        .collect();
    let dim = game.dim.id().to_owned();
    let now = now_ms();
    let mut scene = Scene::default();
    runtime::with(|rt| {
        let r = &rt.registry;
        if r.panicked() {
            return;
        }
        esp::draw(r, &es, view.camera, &mut scene);
        tracers::draw(r, &es, &view, &mut scene);
        STORAGE.with_borrow(|s| storage_esp::draw(r, s, &view, &mut scene));
        FOUND.with_borrow(|f| block_esp::draw(r, f, &view, &mut scene));
        waypoints::draw(r, &rt.modules.waypoints.book, game.dim.id(), &view, &mut scene);
        nametags::draw(r, &es, view.camera, &mut scene);
        item_esp::draw(r, &dropped, view.camera, &mut scene);
        breadcrumbs::draw(r, &rt.modules.trail, &mut scene);
        logout_spots::draw(r, &rt.modules.logouts, &dim, now, &mut scene);
    });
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
    LABELS.with_borrow_mut(|l| *l = (scene.labels, Some(view)));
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
                game.native_text(batch, text, [cx, sy], *color, true);
                cx += tw;
            }
        }
    });
}
