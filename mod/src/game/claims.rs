// Claim ESP, the game side: asks `/claims` and `/claims map` now and then, hides the answers, gives
// them to the module (core `claim_esp`), looks at the ground under its borders, and keeps what it
// remembers in two files per server and account: the player's land and the ground's heights.
// Added as `game::mors_claims`.
use crate::game::Game;
use ::mors::core::modules::claim_book::Book;
use ::mors::core::modules::claim_draw::{Config, Follow};
use ::mors::core::modules::claim_esp as ce;
use ::mors::core::modules::claim_ground::{Edge, Ground, Profile};
use ::mors::core::registry::NoticeKind;
use ::mors::core::runtime;
use horizon_world::{heightmap::HeightmapState, worldgen::terrain::TerrainBlockStates};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;

/// Sides looked at a tick for their surface, round and round the near ones.
const SCANS_PER_TICK: usize = 3;
/// Ticks between two saves of the ground's heights.
const SAVE_GROUND: u32 = 100;
/// How near a side has to be for the floor at the player's height to be looked for.
const FLOOR_REACH: f64 = 64.0;

thread_local! {
    /// The file of the book in memory: the server and the account it is of.
    static FILE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// The next side to look at, and ticks.
    static SCAN: Cell<(usize, u32)> = const { Cell::new((0, 0)) };
}

fn file(game: &Game<'_>) -> Option<PathBuf> {
    let remote = game.remote.as_ref()?;
    let key: String = format!("{}-{}", remote.session.address, remote.session.name)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' })
        .collect();
    Some(game.native_data_dir(::mors::ID).join("claims").join(format!("{key}.txt")))
}

fn save(path: &std::path::Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let partial = path.with_extension("partial");
    if std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, path)).is_err() {
        log::warn!("Mors: claims not saved to {}", path.display());
    }
}

/// Once a tick.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let (on, refresh) = runtime::with(|rt| (rt.registry.is_on(ce::ID), rt.registry.int(ce::ID, "refresh")));
    let file = if on { file(game) } else { None };
    let ticks = SCAN.get().1.wrapping_add(1);
    SCAN.set((SCAN.get().0, ticks));
    // What was learnt is written as it comes, the ground's heights now and then; another server's
    // or account's files are read in their place.
    let switching = FILE.with_borrow(|now| *now != file);
    let (book, ground) = runtime::with(|rt| {
        let s = &mut rt.modules.claim_esp;
        let book = std::mem::take(&mut s.book.dirty).then(|| s.book.format());
        let due = switching || ticks % SAVE_GROUND == 0;
        let ground = (due && std::mem::take(&mut s.ground.dirty)).then(|| s.ground.format());
        (book, ground)
    });
    let open = FILE.with_borrow_mut(|now| {
        if let Some(path) = now.as_deref() {
            if let Some(text) = book {
                save(path, &text);
            }
            if let Some(text) = ground {
                save(&path.with_extension("ground"), &text);
            }
        }
        switching.then(|| {
            *now = file.clone();
            let read = |path: PathBuf| std::fs::read_to_string(path).ok();
            let book = file.clone().and_then(read).map_or_else(Book::default, |t| Book::parse(&t));
            let ground = file.as_ref().map(|p| p.with_extension("ground")).and_then(read);
            (book, ground.map_or_else(Ground::default, |t| Ground::parse(&t)))
        })
    });
    if let Some((book, ground)) = open {
        runtime::with(|rt| rt.modules.claim_esp.open(book, ground));
    }
    if file.is_none() {
        return;
    }
    let Some(p) = game.player.as_ref() else { return };
    let position = [p.position.x, p.position.y, p.position.z];
    let at = ((p.position.x.floor() as i32) >> 4, (p.position.z.floor() as i32) >> 4);
    let dim = game.dim.id().to_owned();
    look_at_ground(game, &dim, position, ticks);
    let Some(ask) = runtime::with(|rt| rt.modules.claim_esp.due(&dim, at, refresh)) else { return };
    // Sent as a mod sends it: as a typed line it would join what the up arrow recalls in chat.
    let _ = game.send_chat(ask.command());
}

/// A block the ground is made of: one that holds a player or a fluid, leaves and trunks aside.
fn ground_at(game: &Game<'_>, x: i32, y: i32, z: i32) -> bool {
    let state = game.world.block(x, y, z);
    let facts = game.pack.assets.properties.heightmap_state(state);
    (facts.blocks_motion_in_heightmap_no_leaves() || facts.has_fluid())
        && !game.pack.assets.registry.state(state).is_some_and(|s| {
            let name = s.name.to_string();
            name.ends_with("_log") || name.ends_with("_stem") || name.ends_with("_wood")
        })
}

/// The top of a loaded column's surface.
fn surface(game: &Game<'_>, x: i32, z: i32) -> Option<i32> {
    if !game.world.loaded(x, z) {
        return None;
    }
    let layout = game.world.layout();
    (layout.min_y()..layout.max_y()).rev().find(|&y| ground_at(game, x, y, z)).map(|y| y + 1)
}

/// The floor of a loaded column nearest under head height: ground with room over it.
fn floor(game: &Game<'_>, x: i32, z: i32, feet: i32) -> Option<i32> {
    if !game.world.loaded(x, z) {
        return None;
    }
    let mut over = ground_at(game, x, feet + 3, z);
    for y in (feet - 12..feet + 3).rev() {
        let here = ground_at(game, x, y, z);
        if here && !over {
            return Some(y + 1);
        }
        over = here;
    }
    None
}

/// The heights along a side by `height`, the higher of the two columns it parts; none while
/// neither of its chunks has any.
fn profile(edge: Edge, height: impl Fn(i32, i32) -> Option<i32>) -> Option<Profile> {
    let tops: [Option<i32>; 16] =
        std::array::from_fn(|i| edge.columns(i as i32).iter().filter_map(|&(x, z)| height(x, z)).max());
    let any = tops.iter().flatten().next().copied()?;
    Some(tops.map(|t| t.unwrap_or(any) as i16))
}

/// What Claim ESP's fence and ground lines stand on: the surface under a few sides a tick, and the
/// floor under the near ones where the player's height counts.
fn look_at_ground(game: &Game<'_>, dim: &str, [x, y, z]: [f64; 3], ticks: u32) {
    let (edges, follow) =
        runtime::with(|rt| (rt.modules.claim_esp.edges(&rt.registry, x, z), Config::read(&rt.registry).follow));
    if edges.is_empty() {
        return;
    }
    let roofed = game.world.shape.has_ceiling;
    let feet = y.floor() as i32;
    if ticks % 10 == 0 {
        // Under a roof, or under the ground: the surface is out of sight overhead.
        let under = roofed || surface(game, x.floor() as i32, z.floor() as i32).is_some_and(|top| top > feet + 2);
        runtime::with(|rt| rt.modules.claim_esp.underground = under);
    }
    // A dimension with a ceiling has no surface to remember: its top is the roof.
    if !roofed && follow != Follow::Player {
        let mut next = SCAN.get().0;
        let mut seen = Vec::new();
        for _ in 0..edges.len() {
            if seen.len() >= SCANS_PER_TICK {
                break;
            }
            let edge = edges[next % edges.len()];
            next = next.wrapping_add(1);
            if let Some(p) = profile(edge, |x, z| surface(game, x, z)) {
                seen.push((edge, p));
            }
        }
        SCAN.set((next % edges.len(), ticks));
        runtime::with(|rt| {
            for (edge, p) in seen {
                rt.modules.claim_esp.ground.see(dim, edge, p);
            }
        });
    }
    let floors =
        follow == Follow::Player || (follow == Follow::Auto && runtime::with(|rt| rt.modules.claim_esp.underground));
    if floors && ticks % 5 == 0 {
        let level: std::collections::BTreeMap<Edge, Profile> = edges
            .iter()
            .take_while(|e| e.distance(x, z) <= FLOOR_REACH)
            .filter_map(|&e| Some((e, profile(e, |x, z| floor(game, x, z, feet))?)))
            .collect();
        runtime::with(|rt| rt.modules.claim_esp.level = level);
    }
}

/// A system message from the server: true when it is a line of an answer, which then does not show.
pub(in crate::game) fn incoming(text: &str, key: Option<&str>) -> bool {
    if !runtime::with(|rt| rt.registry.is_on(ce::ID)) {
        return false;
    }
    let (hide, unknown) = runtime::with(|rt| {
        let s = &mut rt.modules.claim_esp;
        let unknown = s.unknown(text, key);
        (s.feed(text) || unknown, unknown)
    });
    if unknown {
        runtime::with(|rt| {
            if let Some(i) = rt.registry.index(ce::ID) {
                rt.registry.set_on(i, false);
            }
            rt.registry
                .notify(NoticeKind::Warn, ::mors::core::lang::tr("Claim ESP: this server has no /claims").into_owned());
        });
    }
    hide
}
