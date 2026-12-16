// Seed ESP & Hunt, the game side: structures, biomes, foreseen spawners & features, arbitrary
// blocks by world seed (with live suppression when mined), source-filtered items & enchanted books,
// librarian roll stream prediction & guide, end ship elytra & loot chest tracking, Freecam
// container loot peek, Hunt compass/beam/tracer/ping, and SeedEspPicker integration.
// Added as `game::remote::mors_seed_esp`.

use super::mors_seed::{current_hashed, current_seed, terrain};
use crate::game::{Game, Screen};
use ::mors::core::modules::seed_esp as mod_esp;
use ::mors::core::registry::NoticeKind;
use ::mors::core::runtime;
use ::mors::core::scene::{Label, Scene, Shape};
use ::mors::core::seed_esp::biomes;
use ::mors::core::seed_esp::blocks;
use ::mors::core::seed_esp::books;
use ::mors::core::seed_esp::picker::EspAct;
use ::mors::core::seed_esp::sources::{BookSource, BookSources, ItemSource, ItemSources};
use ::mors::core::seed_esp::structures as st;
use ::mors::core::world::View;
use horizon_client::chunk::PendingContainerLoot;
use horizon_client::containers::BlockEntity;
use horizon_client::extras::Corner;
use horizon_client::extras_hud::Corners;
use horizon_client::hud::{rgba, HudBatch};
use horizon_client::items::ItemStack;
use horizon_client::merchant::{self, MerchantOffer, TradeContext, Trades};
use horizon_client::mobs::spawner::{SpawnDataExt, SpawnerExt};
use horizon_client::mobs::Species;
use horizon_client::sound_engine::MASTER;
use horizon_client::streaming::{ChunkGenerator as _, Proto};
use horizon_client::structure_blocks::{loot_data, loot_item_with_components};
use horizon_client::text::Text;
use horizon_core::nbt::{JavaString, Tag};
use horizon_protocol::packets::play::Serverbound;
use horizon_world::loot::LootData;
use horizon_world::worldgen::structure::start::StructureStart;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const SAVE_FILE: &str = "seed_esp.txt";
const OVERWORLD: &str = "minecraft:overworld";
const NETHER: &str = "minecraft:the_nether";
const END: &str = "minecraft:the_end";
const PING_EVERY: u32 = 40;
const CHUNKS_PER_TICK: usize = 4;
const BOOK_BATCH: usize = 2_000;
const BOOK_AHEAD: usize = 20_000;
const CLICK_FRESH_MS: u64 = 20_000;
const VILLAGER_SETTLED_TICKS: u32 = 40;
const TRADES_SAVE_EVERY_MS: u64 = 30_000;

static ASK_WINDOW: AtomicBool = AtomicBool::new(false);
static GRID: LazyLock<Mutex<biomes::Grid>> = LazyLock::new(Mutex::default);
static LOOT_CACHE: Mutex<Option<Arc<LootData>>> = Mutex::new(None);
static TRADES_CACHE: Mutex<Option<Arc<Trades>>> = Mutex::new(None);

struct Peek {
    title: String,
    rows: usize,
    items: Vec<Option<ItemStack>>,
    at: [i32; 3],
    ticks: u32,
}

thread_local! {
    static TICKS: Cell<u32> = const { Cell::new(0) };
    static PING_TICK: Cell<u32> = const { Cell::new(0) };
    static PEEK: RefCell<Option<Peek>> = const { RefCell::new(None) };
    static IN_VIEW: RefCell<HashMap<u32, u32>> = RefCell::new(HashMap::new());
    static TRADES_SAVED_AT: Cell<u64> = const { Cell::new(0) };
    static CATALOG_WORLD: RefCell<Option<i64>> = const { RefCell::new(None) };
    static OPEN_CART_POS: Cell<Option<[i32; 3]>> = const { Cell::new(None) };
    static SAVED_TEXT: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub(in crate::game) fn ask_window() {
    ASK_WINDOW.store(true, Ordering::Relaxed);
}

pub(in crate::game) fn take_window_ask() -> bool {
    ASK_WINDOW.swap(false, Ordering::Relaxed)
}

fn data_dir(game: &Game<'_>) -> PathBuf {
    game.native_data_dir(::mors::ID)
}

fn save_path(game: &Game<'_>) -> PathBuf {
    data_dir(game).join(SAVE_FILE)
}

fn trades_path(game: &Game<'_>, world: i64) -> PathBuf {
    data_dir(game).join("trades").join(format!("{world}.txt"))
}

fn save_settings(game: &Game<'_>, text: &str) {
    let changed = SAVED_TEXT.with_borrow_mut(|prev| {
        if prev.as_deref() == Some(text) {
            false
        } else {
            *prev = Some(text.to_owned());
            true
        }
    });
    if !changed {
        return;
    }
    let path = save_path(game);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, text);
}

fn load_settings_if_needed(game: &Game<'_>) {
    let loaded = st::state(|s| s.loaded);
    if loaded {
        return;
    }
    let text = std::fs::read_to_string(save_path(game)).ok();
    st::state(|s| {
        if let Some(text) = text {
            let parsed = st::Settings::deserialize(&text);
            *s.settings() = parsed;
            SAVED_TEXT.with_borrow_mut(|p| *p = Some(text));
        } else {
            let _ = s.settings();
        }
        s.loaded = true;
    });
}

fn sync_from_registry(game: &Game<'_>) {
    let (esp, hunting, range, count, by_seed) = runtime::with(|rt| {
        let r = &rt.registry;
        let ok = !r.panicked();
        (
            ok && r.is_on(mod_esp::ID),
            ok && r.is_on(mod_esp::HUNT_ID),
            r.int(mod_esp::ID, "range").clamp(2, 8) as i32,
            r.int(mod_esp::ID, "count").clamp(1, 50) as usize,
            r.bool(mod_esp::ID, "by_seed"),
        )
    });
    let to_save = st::state(|s| {
        s.esp = esp;
        s.hunting = hunting;
        let settings = s.settings();
        settings.range = range;
        settings.count = count;
        settings.blocks_by_seed = by_seed;
        if s.dirty {
            s.dirty = false;
            Some(s.settings_ref().serialize())
        } else {
            None
        }
    });
    if let Some(text) = to_save {
        save_settings(game, &text);
    }
}

fn dim_id(game: &Game<'_>) -> &'static str {
    match game.dim.id() {
        NETHER => NETHER,
        END => END,
        _ => OVERWORLD,
    }
}

fn player_pos(game: &Game<'_>) -> Option<[f64; 3]> {
    game.player
        .as_ref()
        .map(|p| [p.position.x, p.position.y, p.position.z])
}

fn pretty_id(id: &str) -> String {
    let bare = id.split(':').next_back().unwrap_or(id);
    bare.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => format!("{}{}", f.to_uppercase(), c.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn block_display_name(game: &Game<'_>, id: &str) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    game.pack
        .names
        .display_get(&format!("block.{ns}.{path}"))
        .unwrap_or_else(|| game.pack.names.display_item(id))
}

fn entity_display_name(game: &Game<'_>, id: &str) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    game.pack
        .names
        .display_get(&format!("entity.{ns}.{path}"))
        .unwrap_or_else(|| pretty_id(id))
}

fn enchant_display_name(game: &Game<'_>, id: &str) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    game.pack
        .names
        .display_get(&format!("enchantment.{ns}.{path}"))
        .unwrap_or_else(|| pretty_id(id))
}

pub(in crate::game) fn populate_catalogs(game: &mut Game<'_>) {
    // Players online + nearby skins
    let mut players_raw: Vec<(String, String)> = Vec::new();
    if let Some((tab, _, _)) = game.remote_tab_players() {
        for tp in tab {
            if !tp.name.is_empty() {
                let skin = game.face_skin(tp.uuid, &tp.skin);
                players_raw.push((tp.name, skin));
            }
        }
    }
    for m in &game.mobs {
        if m.kind.id == st::PLAYER
            && let Some(name) = game.remote_player_name(m.id).map(str::to_owned)
            && !players_raw.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name))
        {
            players_raw.push((name, String::new()));
        }
    }
    let mob_list: Vec<(String, String, String)> = game
        .res
        .mob_types()
        .values()
        .map(|mt| {
            let name = entity_display_name(game, &mt.id);
            (mt.id.clone(), name, mt.category.clone())
        })
        .collect();
    let mobs_cat = st::mob_catalog(mob_list, &players_raw, "All mobs", "Players");

    // Unique block IDs from BlockRegistry + custom typed blocks already in settings
    let reg = game.pack.assets.registry;
    let mut seen_blocks: BTreeSet<String> = BTreeSet::new();
    let mut block_pairs: Vec<(String, String)> = Vec::new();
    for raw_id in 0..reg.len() {
        if let Some(bs) = reg.state(horizon_world::registry::BlockStateId(raw_id as u32))
            && seen_blocks.insert(bs.name.clone())
        {
            let name = block_display_name(game, &bs.name);
            block_pairs.push((bs.name.clone(), name));
        }
    }
    block_pairs.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    let base_blocks = st::thing_catalog(block_pairs.into_iter(), st::BLOCK_PREFIX, "");
    let known_mob = |id: &str| game.res.mob_types().contains_key(id);
    let blocks_cat = st::with_spawners(base_blocks, known_mob, |m| {
        format!("Spawner: {}", entity_display_name(game, m))
    });

    // Unique items
    let mut item_pairs: Vec<(String, String)> = game
        .res
        .items()
        .items
        .keys()
        .map(|k| {
            let id = k.to_string();
            let name = game.pack.names.display_item(&id);
            (id, name)
        })
        .collect();
    item_pairs.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    let items_cat = st::thing_catalog(item_pairs.into_iter(), st::ITEM_PREFIX, "All dropped items");

    let structures_cat = st::structure_catalog(false, |k| st::structure_label(st::STRUCTURES[k].key));
    let biomes_cat = st::structure_catalog(true, |k| st::structure_label(st::STRUCTURES[k].key));
    let books_cat: Vec<st::Entry> = st::ENCHANTMENTS
        .iter()
        .map(|e| st::Entry {
            id: format!("{}{e}", books::BOOK_PREFIX),
            name: enchant_display_name(game, e),
            icon: st::ENCHANTED_BOOK.to_owned(),
            face: None,
        })
        .collect();

    st::state(|s| {
        s.catalogs[st::Tab::Mobs.index()] = mobs_cat;
        s.catalogs[st::Tab::Blocks.index()] = blocks_cat;
        s.catalogs[st::Tab::Items.index()] = items_cat;
        s.catalogs[st::Tab::Structures.index()] = structures_cat;
        s.catalogs[st::Tab::Books.index()] = books_cat;
        s.catalogs[st::Tab::Biomes.index()] = biomes_cat;
    });
}

fn loot_tables(game: &Game<'_>) -> Option<Arc<LootData>> {
    if let Ok(guard) = LOOT_CACHE.lock()
        && let Some(data) = guard.as_ref()
    {
        return Some(data.clone());
    }
    let arc = loot_data(&game.options.resources, &game.pack_files(), game.res.item_defaults())?;
    if let Ok(mut guard) = LOOT_CACHE.lock() {
        *guard = Some(arc.clone());
    }
    Some(arc)
}

fn trade_tables(game: &Game<'_>) -> Arc<Trades> {
    if let Ok(guard) = TRADES_CACHE.lock()
        && let Some(data) = guard.as_ref()
    {
        return data.clone();
    }
    let arc = Arc::new(Trades::load(&game.options.resources, &game.pack_files()));
    if let Ok(mut guard) = TRADES_CACHE.lock() {
        *guard = Some(arc.clone());
    }
    arc
}

pub(in crate::game) fn apply_acts(game: &mut Game<'_>, acts: Vec<EspAct>) -> bool {
    let mut close = false;
    let mut save = false;
    let mut refresh = false;
    for act in acts {
        match act {
            EspAct::Close => close = true,
            EspAct::Save => save = true,
            EspAct::PlayClick => {
                let seed = game.audio.next_sound_seed();
                let _ = game.audio.play_on_seeded(MASTER, "minecraft:ui.button.click", None, 0.25, 1.0, seed);
            }
            EspAct::RefreshCatalogs => refresh = true,
            EspAct::StateChanged => {
                save = true;
                sync_state_to_registry();
            }
        }
    }
    if refresh {
        populate_catalogs(game);
    }
    if save {
        let text = st::state(|s| {
            s.dirty = false;
            s.settings_ref().serialize()
        });
        save_settings(game, &text);
    }
    refresh_list_rows(game);
    close
}

fn sync_state_to_registry() {
    let (range, count, by_seed) = st::state(|s| {
        let r = s.settings();
        (r.range, r.count, r.blocks_by_seed)
    });
    runtime::with(|rt| {
        rt.registry.set(mod_esp::ID, "range", ::mors::core::Value::Int(i64::from(range)));
        rt.registry.set(mod_esp::ID, "count", ::mors::core::Value::Int(count as i64));
        rt.registry.set(mod_esp::ID, "by_seed", ::mors::core::Value::Bool(by_seed));
    });
}

fn refresh_list_rows(game: &Game<'_>) {
    let at = player_pos(game).unwrap_or([0.0, 64.0, 0.0]);
    let dim = dim_id(game);
    st::state(|s| {
        let settings = s.settings_ref();
        // Structures list
        let mut s_rows = Vec::new();
        for (k_idx, kind) in st::STRUCTURES.iter().enumerate() {
            if st::is_hidden_kind(k_idx) || st::is_biome_kind(k_idx) || kind.dimension != dim {
                continue;
            }
            let id = st::structure_id(k_idx);
            if !settings.shown.0.contains(&id) && !settings.hunted.0.contains(&id) {
                continue;
            }
            let list = s.laid.nearest(k_idx, at, settings.count);
            for st_entry in list {
                let p = kind.at(st_entry);
                let d = st::flat_distance(at, p).round() as i64;
                let suffix = st_entry.ship.map_or("", |_| " [Ship]");
                let text = format!("{}{} — {} {} ({d}m)", st::structure_label(kind.key), suffix, p[0].round() as i32, p[2].round() as i32);
                let col = if settings.hunted.0.contains(&id) { st::HUNTED } else { kind.color };
                s_rows.push(st::ListRow {
                    text,
                    color: col,
                    kind: Some(k_idx),
                    chunk: Some(st_entry.chunk),
                    stream_level: None,
                });
            }
        }
        s.list_rows[st::Tab::Structures.index()] = s_rows;

        // Biomes list
        let mut b_rows = Vec::new();
        for (k_idx, kind) in st::STRUCTURES.iter().enumerate() {
            if !st::is_biome_kind(k_idx) || kind.dimension != dim {
                continue;
            }
            let id = st::structure_id(k_idx);
            if !settings.shown.0.contains(&id) && !settings.hunted.0.contains(&id) {
                continue;
            }
            let list = s.laid.nearest(k_idx, at, settings.count);
            for st_entry in list {
                let p = kind.at(st_entry);
                let d = st::flat_distance(at, p).round() as i64;
                let text = format!("{} — {} {} {} ({d}m)", st::structure_label(kind.key), p[0].round() as i32, p[1].round() as i32, p[2].round() as i32);
                let col = if settings.hunted.0.contains(&id) { st::HUNTED } else { kind.color };
                b_rows.push(st::ListRow {
                    text,
                    color: col,
                    kind: Some(k_idx),
                    chunk: Some(st_entry.chunk),
                    stream_level: None,
                });
            }
        }
        s.list_rows[st::Tab::Biomes.index()] = b_rows;

        // Books list: librarian roll forecast ahead for wanted books
        let mut bk_rows = Vec::new();
        let books_wanted: Vec<String> = settings.shown.books().into_iter().map(str::to_owned).collect();
        for lvl in 0..books::BOOK_LEVELS {
            let stream = &s.books.streams[lvl];
            let Some(start) = stream.best() else { continue };
            let next_hit = stream.find(start, BOOK_AHEAD, |b| books_wanted.iter().any(|w| w == &b.enchantment));
            if let Some((idx, bk)) = next_hit {
                let ahead = idx.saturating_sub(start);
                bk_rows.push(st::ListRow {
                    text: format!(
                        "Lv{}: {} {} ({} em) — {} rolls ahead",
                        lvl + 1,
                        pretty_id(&bk.enchantment),
                        books::roman(bk.level),
                        bk.price,
                        ahead
                    ),
                    color: 0xFFC070FF,
                    kind: None,
                    chunk: None,
                    stream_level: Some(lvl),
                });
            }
        }
        s.list_rows[st::Tab::Books.index()] = bk_rows;
    });
}

// -----------------------------------------------------------------------------
// Background workers: structures, biomes, loot chests, foreseen spawners & SeedBlocks
// -----------------------------------------------------------------------------

fn structures_worker(game: &Game<'_>, seed: Option<i64>, dim: &'static str, at: [f64; 3], active_kinds: &[usize], count: usize) {
    let Some(seed) = seed else { return };
    let (todo, need_rings) = st::state(|s| {
        if s.laid.seed != Some(seed) || s.laid.dimension != dim {
            s.laid.reset(Some(seed), dim);
        }
        let rings_needed = dim == OVERWORLD
            && s.laid.rings.is_none()
            && active_kinds.iter().any(|&k| st::STRUCTURES[k].placement == st::Placement::Rings);
        if s.laid.busy {
            return (Vec::new(), false);
        }
        let todo = s.laid.todo(active_kinds, seed, [at[0], at[2]], count);
        if !todo.is_empty() || rings_needed {
            s.laid.busy = true;
        }
        (todo, rings_needed)
    });
    if todo.is_empty() && !need_rings {
        return;
    }
    let Some(t) = terrain(game, seed, dim) else {
        st::state(|s| s.laid.busy = false);
        return;
    };
    let generation = st::state(|s| s.laid.generation);
    std::thread::spawn(move || {
        let mut rings_out = None;
        if need_rings {
            rings_out = t
                .ring_positions("strongholds")
                .map(|v| v.into_iter().map(|cp| [cp.x, cp.z]).collect::<Vec<_>>());
        }
        let mut asked = Vec::new();
        let mut found = Vec::new();
        for (set, chunk) in todo {
            asked.push((set, chunk));
            for start in t.starts_at(chunk[0], chunk[1]) {
                if let Some(s_entry) = structure_from_start(set, chunk, &start) {
                    found.push(s_entry);
                }
            }
        }
        st::state(|s| {
            if s.laid.generation == generation {
                s.laid.busy = false;
                if let Some(r) = rings_out {
                    s.laid.rings = Some(r);
                }
                for (set, chunk) in asked {
                    s.laid.asked.insert((set, chunk));
                }
                for f in found {
                    if !s.laid.found.iter().any(|x| x.set == f.set && x.chunk == f.chunk && x.name == f.name) {
                        s.laid.found.push(f);
                    }
                }
            }
        });
    });
}

fn structure_from_start(set: &'static str, chunk: [i32; 2], start: &StructureStart) -> Option<st::Structure> {
    let bb = start.bounding_box;
    let mut ship: Option<([i32; 3], [i32; 3])> = None;
    let mut library: Option<[i32; 3]> = None;
    for p in &start.pieces {
        let tname = p.type_name();
        if start.name == "minecraft:end_city"
            && let Some(tag) = p.save()
            && let Some(Tag::String(tmpl)) = tag.get(&JavaString::from("Template"))
            && tmpl.to_string_lossy().contains("ship")
        {
            let pb = p.bounding_box();
            ship = Some((pb.min, pb.max));
        }
        if start.name == "minecraft:stronghold" && tname.contains("Library") {
            let pb = p.bounding_box();
            library = Some([
                (pb.min[0] + pb.max[0]) / 2,
                (pb.min[1] + pb.max[1]) / 2,
                (pb.min[2] + pb.max[2]) / 2,
            ]);
        }
    }
    // Check set match heuristically by structure name mapping
    let matches_set = match set {
        "villages" => start.name.starts_with("minecraft:village"),
        "pillager_outposts" => start.name == "minecraft:pillager_outpost",
        "woodland_mansions" => start.name == "minecraft:mansion",
        "ocean_monuments" => start.name == "minecraft:monument",
        "strongholds" => start.name == "minecraft:stronghold",
        "desert_pyramids" => start.name == "minecraft:desert_pyramid",
        "jungle_temples" => start.name == "minecraft:jungle_pyramid",
        "swamp_huts" => start.name == "minecraft:swamp_hut",
        "igloos" => start.name == "minecraft:igloo",
        "shipwrecks" => start.name.starts_with("minecraft:shipwreck"),
        "ocean_ruins" => start.name.starts_with("minecraft:ocean_ruin"),
        "buried_treasures" => start.name == "minecraft:buried_treasure",
        "ruined_portals" => start.name.starts_with("minecraft:ruined_portal"),
        "ancient_cities" => start.name == "minecraft:ancient_city",
        "trial_chambers" => start.name == "minecraft:trial_chambers",
        "trail_ruins" => start.name == "minecraft:trail_ruins",
        "mineshafts" => start.name.starts_with("minecraft:mineshaft"),
        "abandoned_camp" => start.name.starts_with("minecraft:abandoned_camp"),
        "nether_complexes" => matches!(start.name.as_str(), "minecraft:fortress" | "minecraft:bastion_remnant"),
        "end_cities" => start.name == "minecraft:end_city",
        _ => true,
    };
    if !matches_set {
        return None;
    }
    Some(st::Structure {
        set,
        name: start.name.clone(),
        chunk,
        min: bb.min,
        max: bb.max,
        ship,
        chests: None,
        library,
        abandoned: start.name.contains("abandoned"),
    })
}

fn biomes_worker(game: &Game<'_>, seed: Option<i64>, dim: &'static str, at: [f64; 3], biome_kinds: &[usize], count: usize) {
    let Some(seed) = seed else { return };
    let job = st::state(|s| {
        if s.laid.biome_busy || !s.laid.biomes_wanted(biome_kinds, [at[0], at[2]], count) {
            return None;
        }
        s.laid.biome_busy = true;
        Some((s.laid.generation, s.pin))
    });
    let Some((generation, pin)) = job else { return };
    let Some(t) = terrain(game, seed, dim) else {
        st::state(|s| s.laid.biome_busy = false);
        return;
    };
    let kinds = biome_kinds.to_vec();
    std::thread::spawn(move || {
        let mut grid = GRID.lock().unwrap_or_else(|e| e.into_inner());
        grid.of(seed, dim);
        let search = grid.search(&st::STRUCTURES, &kinds, [at[0], at[2]], count, biomes::PER_JOB, |quarts| {
            t.noise_biomes(quarts)
        });
        let cell = biomes::cell_of([at[0], at[2]]);
        st::state(|s| {
            if s.laid.generation == generation {
                s.laid.biome_busy = false;
                s.laid.put_places(search.places, pin);
                if search.done {
                    s.laid.biomes_done = Some((kinds, cell, count));
                }
            }
        });
    });
}

fn roll_pending_loot(
    loot: Option<&LootData>,
    pending: &PendingContainerLoot,
    biome: Option<&str>,
) -> (Vec<st::Loot>, Vec<(&'static str, u32)>, Vec<Option<ItemStack>>) {
    let Some(loot) = loot else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let table_id = pending.table_id();
    let seed = pending.seed_value().unwrap_or(0);
    let mut rolled = loot.fill(&table_id, seed, 27, biome);
    let mut stacks = Vec::new();
    let mut inspect = Vec::new();
    for slot_opt in rolled.drain(..) {
        if let Some(ls) = slot_opt {
            let stack = loot_item_with_components(&ls);
            let enchs: Vec<(String, u32)> = stack
                .enchantments()
                .iter()
                .chain(stack.stored_enchantments())
                .map(|(k, l)| (k.to_string(), *l))
                .collect();
            inspect.push((stack.item.to_string(), enchs));
            stacks.push(Some(stack));
        } else {
            stacks.push(None);
        }
    }
    let borrowed: Vec<(&str, Vec<(&str, u32)>)> = inspect
        .iter()
        .map(|(item, enchs)| (item.as_str(), enchs.iter().map(|(e, l)| (e.as_str(), *l)).collect()))
        .collect();
    let (holds, bks) = st::holds_of(&borrowed);
    (holds, bks, stacks)
}

fn loot_worker(game: &Game<'_>, seed: Option<i64>, dim: &'static str, at: [f64; 3], loot_kinds: &[usize], count: usize) {
    let Some(seed) = seed else { return };
    let todo_idx = st::state(|s| {
        if !s.laid.busy {
            let _ = s.laid.grow_reach(loot_kinds, seed, at, count);
        }
        if s.laid.loot_running.len() >= st::LOOT_JOBS {
            return None;
        }
        let idx = s.laid.loot_todo(loot_kinds, at, count)?;
        let f = &s.laid.found[idx];
        s.laid.loot_running.push((f.set, f.chunk, f.name.clone()));
        Some((idx, f.set, f.chunk, f.name.clone(), s.laid.generation))
    });
    let Some((idx, set, chunk_pos, name, generation)) = todo_idx else { return };
    let Some(t) = terrain(game, seed, dim) else {
        st::state(|s| s.laid.loot_running.retain(|x| *x != (set, chunk_pos, name.clone())));
        return;
    };
    let Some(loot_data_arc) = loot_tables(game) else {
        st::state(|s| s.laid.loot_running.retain(|x| *x != (set, chunk_pos, name.clone())));
        return;
    };
    std::thread::spawn(move || {
        let mut chests = Vec::new();
        let mut worker = t.worker();
        worker.set_structures_only(true);
        let around = |x: i32, z: i32, i: usize| (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
        let mut region: [Proto; 9] = std::array::from_fn(|i| {
            let (cx, cz) = around(chunk_pos[0], chunk_pos[1], i);
            t.proto(&mut worker, cx, cz)
        });
        t.decorate(&mut worker, &mut region);
        let [_, _, _, _, middle, ..] = region;
        let finished = t.finish(middle);
        if let Some(extras) = finished.saved.as_ref() {
            for (pos, pending) in &extras.pending_loot {
                let (holds, bks, _) = roll_pending_loot(Some(&loot_data_arc), pending, None);
                if !holds.is_empty() {
                    chests.push(st::Chest {
                        at: [pos.0, pos.1, pos.2],
                        container: st::Container::Chest,
                        holds,
                        books: bks,
                        wanted: false,
                        wanted_item: false,
                    });
                }
            }
        }
        st::state(|s| {
            s.laid.loot_running.retain(|x| *x != (set, chunk_pos, name.clone()));
            if s.laid.generation == generation && idx < s.laid.found.len() {
                s.laid.put_chests(idx, chests);
            }
        });
    });
}

fn foreseen_worker(game: &Game<'_>, seed: Option<i64>, dim: &'static str, at: [f64; 3], settings: &st::Settings, filtered_kinds: &[usize]) {
    let wants = st::foreseen_wants(&settings.hunted, dim);
    let features: Vec<usize> = filtered_kinds
        .iter()
        .copied()
        .filter(|&k| st::STRUCTURES[k].placement == st::Placement::Features)
        .collect();
    let gone: Vec<[i32; 3]> = st::state(|s| s.world)
        .and_then(|w| settings.chests.get(&w))
        .map(|m| m.iter().filter(|(_, e)| **e == st::Elytra::Gone).map(|(c, _)| *c).collect())
        .unwrap_or_default();
    let job = st::state(|s| {
        if s.foreseen.seed != seed || s.foreseen.dimension != dim {
            s.foreseen.reset(seed, dim);
        }
        if s.laid.seed == s.foreseen.seed && s.laid.dimension == dim {
            s.laid.put_features(&s.foreseen.features, &gone);
        }
        if s.foreseen.busy || seed.is_none() {
            return None;
        }
        let w: &[Option<&str>] = if s.hunting { &wants } else { &[] };
        let laid = &s.laid;
        let tile = s.foreseen.next(at, w, |left| laid.features_short(&features, at, left, settings.count))?;
        s.foreseen.busy = true;
        Some((tile, s.foreseen.generation))
    });
    let (Some((tile, generation)), Some(seed)) = (job, seed) else { return };
    let Some(t) = terrain(game, seed, dim) else {
        st::state(|s| s.foreseen.busy = false);
        return;
    };
    let loot_arc = loot_tables(game);
    std::thread::spawn(move || {
        let mut found_spawners = Vec::new();
        let mut found_features: Vec<st::Structure> = Vec::new();
        let mut worker = t.worker();
        worker.set_structures_only(false);
        let n = st::SPAWNER_TILE;
        let (x0, z0) = (tile[0] * n, tile[1] * n);
        // Generate chunks + 1-chunk halo so 3x3 decorate works cleanly for every chunk in the tile
        let mut protos: HashMap<(i32, i32), Proto> = HashMap::new();
        for dx in -1..=n {
            for dz in -1..=n {
                protos.insert((x0 + dx, z0 + dz), t.proto(&mut worker, x0 + dx, z0 + dz));
            }
        }
        let around = |x: i32, z: i32, i: usize| (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
        for dx in 0..n {
            for dz in 0..n {
                let (cx, cz) = (x0 + dx, z0 + dz);
                let mut region: [Proto; 9] = std::array::from_fn(|i| protos.remove(&around(cx, cz, i)).expect("tile proto"));
                t.decorate(&mut worker, &mut region);
                let mut f_chests = Vec::new();
                // Re-insert neighbours; finish middle
                for (i, p) in region.into_iter().enumerate() {
                    if i == 4 {
                        let finished = t.finish(p);
                        for (pos, be) in &finished.block_entities {
                            match be {
                                BlockEntity::Spawner(sp) => {
                                    if let Some(mob_id) = sp.next_data().and_then(|d| d.id()) {
                                        found_spawners.push(([pos.0, pos.1, pos.2], mob_id));
                                    }
                                }
                                BlockEntity::TrialSpawner(ts) => {
                                    if let Some(mob_id) = ts.next_spawn_data.as_ref().and_then(|d| d.id()) {
                                        found_spawners.push(([pos.0, pos.1, pos.2], mob_id));
                                    }
                                }
                                _ => {}
                            }
                        }
                        if let Some(extras) = finished.saved.as_ref() {
                            for (pos, pending) in &extras.pending_loot {
                                let table = pending.table_id();
                                for &(prefix, set_name, struct_name) in &st::FEATURE_TABLES {
                                    if table == prefix {
                                        let (holds, bks, _) = roll_pending_loot(loot_arc.as_deref(), pending, None);
                                        if !holds.is_empty() {
                                            f_chests.push((
                                                set_name,
                                                struct_name,
                                                st::Chest {
                                                    at: [pos.0, pos.1, pos.2],
                                                    container: if set_name == st::DESERT_WELLS {
                                                        st::Container::Sand
                                                    } else {
                                                        st::Container::Chest
                                                    },
                                                    holds,
                                                    books: bks,
                                                    wanted: false,
                                                    wanted_item: false,
                                                },
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        protos.insert(around(cx, cz, i), p);
                    }
                }
                for (set_name, struct_name, chest) in f_chests {
                    found_features.push(st::Structure {
                        set: set_name,
                        name: struct_name.to_owned(),
                        chunk: [cx, cz],
                        min: chest.at,
                        max: chest.at,
                        ship: None,
                        chests: Some(vec![chest]),
                        library: None,
                        abandoned: false,
                    });
                }
            }
        }
        st::state(|s| {
            if s.foreseen.generation == generation {
                s.foreseen.busy = false;
                s.foreseen.add(tile, found_spawners, found_features);
            }
        });
    });
}

fn seed_blocks_worker(game: &Game<'_>, seed: Option<i64>, dim: &'static str, at: [f64; 3], settings: &st::Settings) {
    if !settings.blocks_by_seed {
        st::state(|s| s.seed_blocks.reset(None, dim, Vec::new()));
        return;
    }
    let all_entries: Vec<String> = settings
        .shown
        .0
        .iter()
        .chain(settings.hunted.0.iter())
        .cloned()
        .collect();
    let targets = blocks::seed_block_targets(all_entries.iter().map(String::as_str), false);
    let center = [(at[0].floor() as i32) >> 4, (at[2].floor() as i32) >> 4];
    let job = st::state(|s| {
        s.seed_blocks.sync(seed, dim, targets.clone());
        if s.seed_blocks.busy || seed.is_none() || targets.is_empty() {
            return None;
        }
        let chunk = s.seed_blocks.next_chunk(center, settings.range)?;
        s.seed_blocks.busy = true;
        Some((chunk, s.seed_blocks.generation))
    });
    let (Some((chunk_pos, generation)), Some(seed)) = (job, seed) else { return };
    let Some(t) = terrain(game, seed, dim) else {
        st::state(|s| s.seed_blocks.busy = false);
        return;
    };
    let target_set: BTreeSet<String> = targets.into_iter().collect();
    let reg = game.pack.assets.registry.clone();
    std::thread::spawn(move || {
        let mut worker = t.worker();
        worker.set_structures_only(false);
        let around = |x: i32, z: i32, i: usize| (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
        let mut region: [Proto; 9] = std::array::from_fn(|i| {
            let (cx, cz) = around(chunk_pos[0], chunk_pos[1], i);
            t.proto(&mut worker, cx, cz)
        });
        t.decorate(&mut worker, &mut region);
        let [_, _, _, _, middle, ..] = region;
        let chunk = t.finish(middle);
        let mut hits: Vec<([i32; 3], String)> = Vec::new();
        let positions = chunk.blocks_where(|sid| {
            reg.state(sid).is_some_and(|st| target_set.contains(&st.name))
        });
        for p in positions {
            let sid = horizon_world::registry::BlockStateId(chunk.get(p.x & 15, p.y, p.z & 15));
            if let Some(st) = reg.state(sid) {
                hits.push(([p.x, p.y, p.z], st.name.clone()));
                if hits.len() >= blocks::SEED_BLOCKS_PER_CHUNK {
                    break;
                }
            }
        }
        st::state(|s| {
            if s.seed_blocks.generation == generation {
                s.seed_blocks.busy = false;
                s.seed_blocks.put_chunk(chunk_pos, hits);
            }
        });
    });
}

fn suppress_loaded_seed_blocks(game: &Game<'_>) {
    let reg = game.pack.assets.registry;
    let check: Vec<([i32; 3], String)> = st::state(|s| {
        s.seed_blocks
            .chunks
            .values()
            .flatten()
            .cloned()
            .collect()
    });
    if check.is_empty() {
        return;
    }
    let mut suppress = Vec::new();
    let mut unsuppress = Vec::new();
    for (pos, id) in check {
        let (cx, cz) = (pos[0] >> 4, pos[2] >> 4);
        if game.world.chunks.get_chunk(cx, cz).is_some() {
            let sid = game.world.block(pos[0], pos[1], pos[2]);
            let matches = reg.state(sid).is_some_and(|s| s.name == id);
            if matches {
                unsuppress.push(pos);
            } else {
                suppress.push(pos);
            }
        }
    }
    if !suppress.is_empty() || !unsuppress.is_empty() {
        st::state(|s| {
            for pos in suppress {
                s.seed_blocks.suppress(pos);
            }
            for pos in unsuppress {
                s.seed_blocks.unsuppress(pos);
            }
        });
    }
}

// -----------------------------------------------------------------------------
// Live chunk block scanner & block-entity spawners
// -----------------------------------------------------------------------------

fn spawner_mob(game: &Game<'_>, at: [i32; 3]) -> Option<String> {
    let key = (at[0], at[1], at[2]);
    match game.world.block_entities.get(&key)? {
        BlockEntity::Spawner(sp) => sp.next_data().and_then(|d| d.id()),
        BlockEntity::TrialSpawner(ts) => ts.next_spawn_data.as_ref().and_then(|d| d.id()),
        _ => None,
    }
}

fn scan_loaded_blocks(game: &Game<'_>, at: [f64; 3], settings: &st::Settings) {
    let reg = game.pack.assets.registry;
    let shown_blocks: Vec<String> = settings.shown.blocks().into_iter().map(str::to_owned).collect();
    let hunted_blocks: Vec<String> = settings.hunted.blocks().into_iter().map(str::to_owned).collect();
    if shown_blocks.is_empty() && hunted_blocks.is_empty() {
        st::state(|s| {
            s.blocks.reset();
            s.drawn.clear();
        });
        return;
    }

    let mask_changed = st::state(|s| {
        if s.blocks.made_from.as_ref() != Some(&(shown_blocks.clone(), hunted_blocks.clone())) {
            let shown_ref: BTreeSet<&str> = shown_blocks.iter().map(String::as_str).collect();
            let hunted_ref: BTreeSet<&str> = hunted_blocks.iter().map(String::as_str).collect();
            s.blocks.mask = blocks::block_mask(
                (0..reg.len()).map(|i| reg.state(horizon_world::registry::BlockStateId(i as u32)).map_or("", |bs| bs.name.as_str())),
                &shown_ref,
                &hunted_ref,
            );
            s.blocks.made_from = Some((shown_blocks.clone(), hunted_blocks.clone()));
            s.blocks.reset();
            true
        } else {
            false
        }
    });
    let _ = mask_changed;

    let center = [(at[0].floor() as i32) >> 4, (at[2].floor() as i32) >> 4];
    let want_chunks = blocks::chunks_around(center, settings.range);
    let mask = st::state(|s| s.blocks.mask.clone());

    let mut to_scan = Vec::new();
    for c in &want_chunks {
        let Some(chunk) = game.world.chunks.get_chunk(c[0], c[1]) else {
            continue;
        };
        let fp: Vec<(u64, u32)> = chunk
            .sections
            .iter()
            .enumerate()
            .map(|(i, sec)| (i as u64, Arc::as_ptr(sec) as usize as u32))
            .collect();
        let cached = st::state(|s| s.blocks.chunks.get(c).is_some_and(|(old_fp, _)| *old_fp == fp));
        if !cached {
            to_scan.push((*c, fp));
            if to_scan.len() >= CHUNKS_PER_TICK {
                break;
            }
        }
    }

    for (c, fp) in to_scan {
        if let Some(chunk) = game.world.chunks.get_chunk(c[0], c[1]) {
            let mut found = Vec::new();
            let positions = chunk.blocks_where(|sid| mask.get(sid.0 as usize).copied().unwrap_or(0) != 0);
            for p in positions {
                let raw = chunk.get(p.x & 15, p.y, p.z & 15);
                found.push(([p.x, p.y, p.z], raw));
                if found.len() >= blocks::BLOCKS_PER_CHUNK {
                    break;
                }
            }
            st::state(|s| {
                s.blocks.chunks.insert(c, (fp, found));
            });
        }
    }

    let keep_chunks: BTreeSet<[i32; 2]> = want_chunks.into_iter().collect();
    let drawn: Vec<st::DrawnBlock> = st::state(|s| {
        s.blocks.chunks.retain(|c, _| keep_chunks.contains(c));
        let mut near: Vec<(f64, st::DrawnBlock)> = Vec::new();
        for list in s.blocks.chunks.values().map(|(_, v)| v) {
            for &(pos, sid) in list {
                let Some(bs) = reg.state(horizon_world::registry::BlockStateId(sid)) else {
                    continue;
                };
                let mob = st::SPAWNER_BLOCKS
                    .contains(&bs.name.as_str())
                    .then(|| spawner_mob(game, pos))
                    .flatten();
                let show_hit = settings.shown.has_block(&bs.name, mob.as_deref());
                let hunt_hit = settings.hunted.has_block(&bs.name, mob.as_deref());
                if !show_hit && !hunt_hit {
                    continue;
                }
                let label = mob
                    .as_deref()
                    .map(|m| format!("Spawner ({})", entity_display_name(game, m)))
                    .or_else(|| Some(block_display_name(game, &bs.name)));
                near.push((
                    st::distance(at, st::block_center(pos)),
                    st::DrawnBlock { at: pos, state: sid, hunted: hunt_hit, name: label },
                ));
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(blocks::BLOCKS_DRAWN);
        near.into_iter().map(|(_, b)| b).collect()
    });
    st::state(|s| s.drawn = drawn);
}

// -----------------------------------------------------------------------------
// End Ship Elytra, Loot Chests, Carts & Librarian Stream Watchers
// -----------------------------------------------------------------------------

fn watch_end_ships(game: &Game<'_>, at: [f64; 3], settings: &mut st::Settings, world: Option<i64>, flash: &mut Option<st::Flash>) {
    let Some(w) = world else { return };
    if dim_id(game) != END {
        return;
    }
    let ships_in_laid: Vec<[i32; 2]> = st::state(|s| {
        s.laid
            .found
            .iter()
            .filter(|f| f.ship.is_some())
            .map(|f| f.chunk)
            .collect()
    });
    for c in ships_in_laid {
        let Some((min, max)) = st::state(|s| s.laid.found.iter().find(|f| f.chunk == c).and_then(|f| f.ship)) else {
            continue;
        };
        let center = st::block_center([
            (min[0] + max[0]) / 2,
            (min[1] + max[1]) / 2,
            (min[2] + max[2]) / 2,
        ]);
        let near = st::flat_distance(at, center) <= st::FRAMELESS_NEAR;
        let frames: Vec<bool> = game
            .item_frames
            .iter()
            .filter(|f| {
                f.pos[0] >= min[0] - 4
                    && f.pos[0] <= max[0] + 4
                    && f.pos[2] >= min[2] - 4
                    && f.pos[2] <= max[2] + 4
            })
            .map(|f| f.item.as_ref().is_some_and(|st| st.item.as_ref() == "minecraft:elytra"))
            .collect();
        let mut misses = st::state(|s| *s.frameless.get(&c).unwrap_or(&0));
        if let Some(judged) = st::judge_ship(&frames, near, &mut misses) {
            let map = settings.ships.entry(w).or_default();
            let prev = map.insert(c, judged);
            if prev != Some(judged) {
                st::state(|s| s.dirty = true);
                let msg = if judged == st::Elytra::Here {
                    "End Ship: Elytra HERE!"
                } else {
                    "End Ship: Elytra GONE!"
                };
                *flash = Some(st::Flash {
                    good: judged == st::Elytra::Here,
                    text: msg.to_owned(),
                    left: st::FLASH_FRAMES,
                });
            }
        }
        st::state(|s| {
            s.frameless.insert(c, misses);
        });
    }
}

fn watch_containers(game: &Game<'_>, at: [f64; 3], settings: &mut st::Settings, world: Option<i64>) {
    let opened_at = st::state(|s| {
        if let Some(op) = s.opened.as_mut() {
            op.ticks += 1;
            Some((op.at, op.ticks))
        } else {
            None
        }
    });
    if let Some((pos, ticks)) = opened_at
        && ticks >= st::OPEN_SETTLE
    {
        let mut stacks: Vec<(String, Vec<(String, u32)>)> = Vec::new();
        for slot in game.slots() {
            if (300..500).contains(&slot)
                && let Some(st_item) = game.slot_view(slot)
                && st_item.count > 0
            {
                let enchs: Vec<(String, u32)> = st_item
                    .enchantments()
                    .iter()
                    .chain(st_item.stored_enchantments())
                    .map(|(k, l)| (k.to_string(), *l))
                    .collect();
                stacks.push((st_item.item.to_string(), enchs));
            }
        }
        if !stacks.is_empty() {
            let borrowed: Vec<(&str, Vec<(&str, u32)>)> = stacks
                .iter()
                .map(|(i, e)| (i.as_str(), e.iter().map(|(k, l)| (k.as_str(), *l)).collect()))
                .collect();
            let (holds, _) = st::holds_of(&borrowed);
            let still: Vec<&str> = stacks.iter().map(|(i, _)| i.as_str()).collect();
            let _ = still;
            st::state(|s| {
                s.laid.set_chest(pos, &holds);
            });
            if holds.is_empty()
                && let Some(w) = world
            {
                settings.chests.entry(w).or_default().insert(pos, st::Elytra::Gone);
                st::state(|s| s.dirty = true);
            }
        }
    }

    // Close opened chest tracking when screen is not open
    if game.screen == Screen::Playing {
        st::state(|s| s.opened = None);
        OPEN_CART_POS.set(None);
    }

    // Check nearby chests / vaults still physically present
    let near_chests: Vec<([i32; 3], st::Container)> = st::state(|s| {
        s.laid
            .found
            .iter()
            .filter_map(|f| f.chests.as_ref())
            .flatten()
            .filter(|c| st::flat_distance(at, st::block_center(c.at)) <= st::CHEST_WATCH)
            .map(|c| (c.at, c.container))
            .collect()
    });
    for (pos, kind) in near_chests {
        let d = st::distance(at, st::block_center(pos));
        if !st::can_miss(kind, d) {
            continue;
        }
        let cx = pos[0] >> 4;
        let cz = pos[2] >> 4;
        if game.world.chunks.get_chunk(cx, cz).is_none() {
            continue;
        }
        let present = match kind {
            st::Container::Cart => game.carts.iter().any(|c| {
                c.kind == crate::game::minecarts::CartKind::Chest
                    && st::distance([c.position.x, c.position.y, c.position.z], st::block_center(pos)) <= 3.0
            }),
            _ => game.world.block_entities.contains_key(&(pos[0], pos[1], pos[2])),
        };
        let mut misses = st::state(|s| *s.chestless.get(&pos).unwrap_or(&0));
        if let Some(exists) = st::judge_chest(present, &mut misses)
            && !exists
            && let Some(w) = world
        {
            settings.chests.entry(w).or_default().insert(pos, st::Elytra::Gone);
            st::state(|s| s.dirty = true);
        }
        st::state(|s| {
            s.chestless.insert(pos, misses);
        });
    }
}

fn watch_librarians(game: &Game<'_>, seed: Option<i64>, dim: &'static str, allow_librarians: bool, settings: &st::Settings) {
    let hashed = st::state(|s| s.world);
    let now = now_ms();
    if let Some(w) = hashed {
        let need_load = st::state(|s| s.books.world != Some(w));
        if need_load {
            let text = std::fs::read_to_string(trades_path(game, w)).unwrap_or_default();
            let lib = books::Library::read(&text);
            st::state(|s| {
                s.books.world = Some(w);
                s.books.library = lib;
                for i in 0..books::BOOK_LEVELS {
                    let (ref line, moved) = s.books.library.places[i];
                    s.books.streams[i].read_places(line, moved);
                }
            });
        }
    }

    // Start background book stream rolling if seed is known
    if let Some(seed) = seed {
        let mut to_roll = Vec::new();
        st::state(|s| {
            if s.books.seed != Some(seed) {
                s.books.seed = Some(seed);
                s.books.job = s.books.job.wrapping_add(1);
                s.books.streams = Default::default();
            }
            for lvl in 0..books::BOOK_LEVELS {
                if !s.books.streams[lvl].done && s.books.streams[lvl].len() < BOOK_BATCH * 4 {
                    to_roll.push((lvl, s.books.streams[lvl].len(), s.books.job));
                }
            }
        });
        for (lvl, already, job_id) in to_roll {
            let trades = trade_tables(game);
            let enchs = game.stations().enchantments.clone();
            let items = game.res.items().clone();
            std::thread::spawn(move || {
                let set_id = format!("minecraft:trade_set/librarian/level_{}", lvl + 1);
                let mut rng = merchant::sequence_random(seed, &set_id);
                let ctx = TradeContext {
                    items: &items,
                    enchantments: &enchs,
                    variant: "minecraft:plains",
                    origin: [0.0, 64.0, 0.0],
                    maps: None,
                };
                // Skip already generated
                for _ in 0..already {
                    let _ = trades.offers_from_set(&ctx, &set_id, &mut rng);
                }
                let mut batch = Vec::with_capacity(BOOK_BATCH);
                for _ in 0..BOOK_BATCH {
                    let offers = trades.offers_from_set(&ctx, &set_id, &mut rng);
                    let lines: Vec<String> = offers.iter().map(format_offer_line).collect();
                    let hash = books::roll_hash(&lines);
                    let bk = books::roll_book(&lines);
                    batch.push((hash, bk));
                }
                st::state(|s| {
                    if s.books.job == job_id {
                        for (h, b) in batch {
                            s.books.streams[lvl].push(h, b.as_ref());
                        }
                        if s.books.streams[lvl].len() >= BOOK_BATCH * 4 {
                            s.books.streams[lvl].done = true;
                        }
                    }
                });
            });
        }
    }

    if !allow_librarians {
        st::state(|s| {
            s.books.marks.clear();
            s.books.guide = None;
        });
        return;
    }

    // Track nearby villagers and inspect merchant session
    let mut visible_ids = BTreeSet::new();
    let mut marks = Vec::new();
    let wanted_books: Vec<String> = settings.shown.books().into_iter().map(str::to_owned).collect();
    let hunted_books: Vec<String> = settings.hunted.books().into_iter().map(str::to_owned).collect();

    for m in &game.mobs {
        if m.removed || !m.alive() || m.species() != Species::Villager {
            continue;
        }
        visible_ids.insert(m.id);
        let settled = IN_VIEW.with_borrow_mut(|map| {
            let n = map.entry(m.id).or_insert(0);
            *n = n.saturating_add(1);
            *n >= VILLAGER_SETTLED_TICKS
        });
        let Some([a, b, c, d]) = game.persist.uuids.get(&m.id).copied() else {
            continue;
        };
        let uuid = format!("{a:08x}{b:08x}{c:08x}{d:08x}");
        let prof = m.extra.profession.id();
        let lvl = m.extra.villager_level.max(1) as u32;
        if settled {
            st::state(|s| {
                let v = s.books.library.villagers.entry(uuid.clone()).or_insert_with(|| books::Villager {
                    uuid: uuid.clone(),
                    dimension: dim.to_owned(),
                    at: [m.position.x.floor() as i32, m.position.y.floor() as i32, m.position.z.floor() as i32],
                    ..Default::default()
                });
                v.at = [m.position.x.floor() as i32, m.position.y.floor() as i32, m.position.z.floor() as i32];
                v.dimension = dim.to_owned();
                v.seen_as(&prof, lvl, now);
            });
        }

        let (label_opt, col, is_hunted) = st::state(|s| {
            if let Some(v) = s.books.library.villagers.get(&uuid) {
                let bks = v.books();
                if let Some((_, bk)) = bks.iter().find(|(_, b)| hunted_books.contains(&b.enchantment)) {
                    return (
                        Some(format!("{} {} ({}em)", pretty_id(&bk.enchantment), books::roman(bk.level), bk.price)),
                        st::HUNTED,
                        true,
                    );
                }
                if let Some((_, bk)) = bks.iter().find(|(_, b)| wanted_books.contains(&b.enchantment)) {
                    return (
                        Some(format!("{} {} ({}em)", pretty_id(&bk.enchantment), books::roman(bk.level), bk.price)),
                        0xFFC070FF,
                        false,
                    );
                }
            }
            (None, 0, false)
        });
        if let Some(lbl) = label_opt {
            let (lo, hi) = (m.bounds().min_position(), m.bounds().max_position());
            marks.push(books::Mark {
                id: m.id,
                bounds: [[lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]],
                label: lbl,
                color: col,
                hunted: is_hunted,
            });
        }
    }
    IN_VIEW.with_borrow_mut(|map| map.retain(|id, _| visible_ids.contains(id)));

    // Inspect currently open merchant screen
    if let Some(m) = game.station.as_ref().and_then(|s| s.merchant.as_ref())
        && !m.session.offers.is_empty()
    {
        let clicked_uuid = st::state(|s| {
            s.books
                .clicked
                .filter(|(_, ts)| now.saturating_sub(*ts) <= CLICK_FRESH_MS)
                .and_then(|(eid, _)| {
                    let [a, b, c, d] = game.persist.uuids.get(&eid).copied()?;
                    Some(format!("{a:08x}{b:08x}{c:08x}{d:08x}"))
                })
        });
        if let Some(uuid) = clicked_uuid {
            let offer_lines: Vec<String> = m.session.offers.iter().map(format_offer_line).collect();
            let rolls = books::rolls_of(&offer_lines, m.session.level.max(1) as u32);
            st::state(|s| {
                let level_idx = (m.session.level.clamp(1, 4) - 1) as usize;
                let fresh = s.books.library.villagers.get(&uuid).is_none_or(|v| v.rolls.len() <= level_idx);
                if let Some(first_roll) = rolls.get(level_idx) {
                    let h = books::roll_hash(first_roll);
                    let sync = s.books.streams[level_idx].observe(h, fresh, now);
                    if let Some(w) = s.books.world {
                        let line = s.books.streams[level_idx].places_line();
                        s.books.library.places[level_idx] = (line, now);
                        let _ = w;
                    }
                    let _ = sync;
                }
                if let Some(v) = s.books.library.villagers.get_mut(&uuid) {
                    v.rolls = rolls;
                    v.seen = now;
                    s.books.dirty = true;
                }
            });
        }
    }

    // Update marks & save trades periodically
    let save_data = st::state(|s| {
        s.books.marks = marks;
        if s.books.dirty && now.saturating_sub(TRADES_SAVED_AT.get()) >= TRADES_SAVE_EVERY_MS {
            s.books.dirty = false;
            s.books.world.map(|w| (w, s.books.library.text()))
        } else {
            None
        }
    });
    if let Some((w, text)) = save_data {
        TRADES_SAVED_AT.set(now);
        let p = trades_path(game, w);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(p, text);
    }
}

fn format_offer_line(o: &MerchantOffer) -> String {
    let enchs: Vec<(&str, u32)> = o
        .result
        .enchantments()
        .iter()
        .chain(o.result.stored_enchantments())
        .map(|(k, l)| (k.as_ref(), *l))
        .collect();
    let a = (o.base_cost_a.stack.item.as_ref(), o.base_cost_a.stack.count.max(1) as u32);
    let b = o.cost_b.as_ref().map(|c| (c.stack.item.as_ref(), c.stack.count.max(1) as u32));
    books::offer_line(o.result.item.as_ref(), &enchs, a, b)
}

// -----------------------------------------------------------------------------
// Main tick + outgoing packet hook
// -----------------------------------------------------------------------------

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    load_settings_if_needed(game);
    sync_from_registry(game);

    let seed = current_seed();
    let hashed = current_hashed();
    st::state(|s| {
        s.seed = seed;
        if s.world != hashed {
            s.world = hashed;
            s.hunt.forget();
            s.blocks.reset();
        }
    });

    if CATALOG_WORLD.with_borrow(|w| *w != hashed) || st::state(|s| s.catalogs[0].is_empty()) {
        if !game.res.items().items.is_empty() {
            populate_catalogs(game);
            CATALOG_WORLD.with_borrow_mut(|w| *w = hashed);
        }
    }

    let (esp, hunting, settings) = st::state(|s| (s.esp, s.hunting, s.settings_ref()));
    if (!esp && !hunting) || game.player.is_none() || game.world.chunks.is_empty() {
        st::state(|s| {
            s.glow.clear();
            s.targets.clear();
            s.drawn.clear();
        });
        PEEK.with_borrow_mut(|p| *p = None);
        return;
    }

    let Some(at) = player_pos(game) else { return };
    let dim = dim_id(game);
    let t = TICKS.get().wrapping_add(1);
    TICKS.set(t);

    // Filter structures & biomes & loot kinds respecting source filters
    let mut active_kinds = Vec::new();
    let mut loot_kinds = Vec::new();
    let mut biome_kinds = Vec::new();
    for (k_idx, kind) in st::STRUCTURES.iter().enumerate() {
        if kind.dimension != dim || st::is_hidden_kind(k_idx) {
            continue;
        }
        let id = st::structure_id(k_idx);
        if settings.shown.0.contains(&id) || settings.hunted.0.contains(&id) {
            if st::is_biome_kind(k_idx) {
                biome_kinds.push(k_idx);
            } else {
                active_kinds.push(k_idx);
            }
        }
    }
    let item_entries: Vec<&str> = settings.shown.items().into_iter().chain(settings.hunted.items()).collect();
    let item_filtered = st::filtered_item_kinds(item_entries.iter().copied(), dim, &settings.item_sources);
    let book_entries: Vec<&str> = settings.shown.books().into_iter().chain(settings.hunted.books()).collect();
    let book_filtered = st::filtered_book_kinds(book_entries.iter().copied(), dim, &settings.book_sources);
    loot_kinds.extend(item_filtered);
    loot_kinds.extend(book_filtered);
    loot_kinds.sort_unstable();
    loot_kinds.dedup();
    active_kinds.extend(loot_kinds.iter().copied());
    active_kinds.sort_unstable();
    active_kinds.dedup();

    structures_worker(game, seed, dim, at, &active_kinds, settings.count);
    biomes_worker(game, seed, dim, at, &biome_kinds, settings.count);
    loot_worker(game, seed, dim, at, &loot_kinds, settings.count);
    foreseen_worker(game, seed, dim, at, &settings, &loot_kinds);
    seed_blocks_worker(game, seed, dim, at, &settings);
    suppress_loaded_seed_blocks(game);

    // Loaded chunk block scanning
    scan_loaded_blocks(game, at, &settings);

    // Librarian trade stream & villager marking (gated by BookSources::Librarians)
    let allow_librarians = settings.librarians && settings.book_sources.allows_librarians();
    watch_librarians(game, seed, dim, allow_librarians, &settings);

    // End ships + containers watcher
    let mut flash: Option<st::Flash> = None;
    let (mut s_clone, world) = st::state(|s| {
        if let Some(f) = s.flash.as_mut() {
            f.left = f.left.saturating_sub(1);
            if f.left == 0 {
                s.flash = None;
            }
        }
        (s.settings_ref(), s.world)
    });
    watch_end_ships(game, at, &mut s_clone, world, &mut flash);
    watch_containers(game, at, &mut s_clone, world);
    st::state(|s| {
        if s.dirty {
            *s.settings() = s_clone;
        }
        if let Some(fl) = flash {
            s.flash = Some(fl);
        }
    });

    // Eye of ender triangulation
    for (id, origin, vel) in game.end.eyes_tracked() {
        if st::state(|s| s.eyes.insert(id)) {
            let dir = [vel[0], vel[2]];
            let from = [origin[0], origin[2]];
            st::state(|s| s.eye_lines.push(st::Line { from, dir }));
        }
    }

    // Entities glow + Hunt target list
    let me_id = game.player.as_ref().map(|p| p.entity_id);
    let mut glow: HashMap<u32, u32> = HashMap::new();
    let mut hunt_targets: Vec<st::Target> = Vec::new();

    let mob_glows = esp && settings.look(st::Tab::Mobs).style.glows();
    let item_glows = esp && settings.look(st::Tab::Items).style.glows();
    for m in &game.mobs {
        if m.removed || !m.alive() || Some(m.id as i32) == me_id {
            continue;
        }
        let is_player = m.kind.id == st::PLAYER;
        let pname = if is_player { game.remote_player_name(m.id) } else { None };
        let show = settings.shown.matches(&m.kind.id, pname);
        let hunt = settings.hunted.matches(&m.kind.id, pname);
        if !show && !hunt {
            continue;
        }
        if (hunt && hunting) || (show && mob_glows) {
            let col = if hunt { st::HUNTED } else { st::color(&m.kind.id, &m.kind.category) };
            glow.insert(m.id, col);
        }
        if hunt {
            let label = pname.map(str::to_owned).unwrap_or_else(|| entity_display_name(game, &m.kind.id));
            let pos = [m.position.x, m.position.y + m.kind.height * 0.5, m.position.z];
            hunt_targets.push(st::Target {
                key: st::Key::Entity(m.id),
                label,
                at: pos,
                distance: st::distance(at, pos),
            });
        }
    }

    // Librarian marks glow & hunt
    if allow_librarians {
        st::state(|s| {
            for mark in &s.books.marks {
                glow.insert(mark.id, mark.color);
                if mark.hunted {
                    let mid = std::array::from_fn(|i| (mark.bounds[0][i] + mark.bounds[1][i]) * 0.5);
                    hunt_targets.push(st::Target {
                        key: st::Key::Entity(mark.id),
                        label: mark.label.clone(),
                        at: mid,
                        distance: st::distance(at, mid),
                    });
                }
            }
        });
    }

    // Dropped items gated by ItemSource::Dropped
    if settings.item_sources.allows_dropped() {
        for d in &game.dropped {
            let id = d.stack.item.as_ref();
            let show = settings.shown.has_item(id);
            let hunt = settings.hunted.has_item(id);
            if !show && !hunt {
                continue;
            }
            if (hunt && hunting) || (show && item_glows) {
                glow.insert(d.id, if hunt { st::HUNTED } else { st::thing_color(id) });
            }
            if hunt {
                let p = [d.position.x, d.position.y + 0.25, d.position.z];
                hunt_targets.push(st::Target {
                    key: st::Key::Entity(d.id),
                    label: game.pack.names.display_item(id),
                    at: p,
                    distance: st::distance(at, p),
                });
            }
        }
    }

    // Loaded hunted blocks + Seed-predicted hunted blocks + Foreseen spawners
    st::state(|s| {
        for db in &s.drawn {
            if db.hunted {
                let p = st::block_center(db.at);
                hunt_targets.push(st::Target {
                    key: st::Key::Block(db.at),
                    label: db.name.clone().unwrap_or_else(|| "Block".to_owned()),
                    at: p,
                    distance: st::distance(at, p),
                });
            }
        }
        if s.settings_ref().blocks_by_seed {
            let hits = s.seed_blocks.hits(at, |id| {
                let b = format!("{}{id}", st::BLOCK_PREFIX);
                (settings.shown.0.contains(&b), settings.hunted.0.contains(&b))
            });
            for h in hits {
                if h.hunted {
                    let p = st::block_center(h.pos);
                    hunt_targets.push(st::Target {
                        key: st::Key::Block(h.pos),
                        label: format!("{} (seed)", pretty_id(&h.block_id)),
                        at: p,
                        distance: st::distance(at, p),
                    });
                }
            }
        }
        for sp_want in st::foreseen_wants(&settings.hunted, dim) {
            for (pos, mob, dist) in s.foreseen.nearest(at, |m| sp_want.is_none_or(|w| w == m), 4) {
                hunt_targets.push(st::Target {
                    key: st::Key::Block(pos),
                    label: format!("Spawner ({})", pretty_id(&mob)),
                    at: st::block_center(pos),
                    distance: dist,
                });
            }
        }
    });

    // Scan Hunt targets & play ping if newly entered
    let (new_hit, action_bar, ping_on) = runtime::with(|rt| {
        (
            None::<st::Target>,
            rt.registry.bool(mod_esp::HUNT_ID, "action_bar"),
            rt.registry.bool(mod_esp::HUNT_ID, "ping"),
        )
    });
    let _ = new_hit;
    let found_new = st::state(|s| {
        s.glow = glow;
        let res = s.hunt.scan(hunt_targets);
        s.targets = res.targets;
        res.new
    });
    if hunting && let Some(new_target) = found_new {
        if action_bar {
            game.show_action_bar(
                Text::literal(format!("Hunt: {} ({:.0}m)", new_target.label, new_target.distance)).with_color(0xFFC020),
            );
        }
        if ping_on && t.saturating_sub(PING_TICK.get()) >= PING_EVERY {
            PING_TICK.set(t);
            let sseed = game.audio.next_sound_seed();
            let _ = game.audio.play_on_seeded(MASTER, "minecraft:entity.experience_orb.pickup", None, 0.45, 1.2, sseed);
        }
    }

    // Expire Freecam peek tooltip when leaving Freecam or after 5s
    PEEK.with_borrow_mut(|peek| {
        if let Some(pk) = peek.as_mut() {
            pk.ticks += 1;
            if pk.ticks > 120 {
                *peek = None;
            }
        }
    });

    if t % 20 == 1 {
        refresh_list_rows(game);
    }
}

pub(in crate::game) fn sent(game: &Game<'_>, packet: &Serverbound) {
    match packet {
        Serverbound::UseItemOn(u) => {
            let pos = u.pos;
            let ticks = TICKS.get();
            st::state(|s| {
                s.clicked_block = Some(pos);
                s.opened = Some(st::Opened { at: pos, ticks: 0, read: None });
            });
            let _ = (ticks, game);
        }
        Serverbound::Interact(i) => {
            if let Ok(id) = u32::try_from(i.id) {
                let now = now_ms();
                st::state(|s| {
                    s.books.clicked = Some((id, now));
                    s.clicked_cart = Some(id);
                });
            }
        }
        _ => {}
    }
}

// -----------------------------------------------------------------------------
// Freecam right-click container / chest cart peek
// -----------------------------------------------------------------------------

pub(in crate::game) fn freecam_peek(game: &mut Game<'_>) -> bool {
    let enabled = runtime::with(|rt| {
        rt.registry.is_on(mod_esp::ID) && rt.registry.bool(mod_esp::ID, "freecam_peek")
    });
    if !enabled {
        return false;
    }
    let Some(cam) = runtime::with(|rt| rt.modules.freecam.cam) else {
        return false;
    };
    let Some(seed) = current_seed() else {
        return false;
    };
    let dir = ::mors::core::modules::freecam::forward(cam.yaw, cam.pitch);
    let Some(hit) = game.clip_ray(cam.position, dir, 64.0) else {
        return false;
    };
    let pos = hit.pos;
    let dim = dim_id(game);
    let Some(t) = terrain(game, seed, dim) else {
        return false;
    };
    let loot_arc = loot_tables(game);
    let cx = pos[0] >> 4;
    let cz = pos[2] >> 4;
    let mut worker = t.worker();
    worker.set_structures_only(true);
    let around = |x: i32, z: i32, i: usize| (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
    let mut region: [Proto; 9] = std::array::from_fn(|i| {
        let (x, z) = around(cx, cz, i);
        t.proto(&mut worker, x, z)
    });
    t.decorate(&mut worker, &mut region);
    let [_, _, _, _, middle, ..] = region;
    let chunk = t.finish(middle);
    let Some(pending) = chunk.saved.as_ref().and_then(|e| e.pending_loot.get(&(pos[0], pos[1], pos[2]))) else {
        return false;
    };
    let (_, _, stacks) = roll_pending_loot(loot_arc.as_deref(), pending, None);
    PEEK.with_borrow_mut(|p| {
        *p = Some(Peek {
            title: format!("Loot {} {} {} ({})", pos[0], pos[1], pos[2], pending.table_id()),
            rows: 3,
            items: stacks,
            at: pos,
            ticks: 0,
        });
    });
    true
}

// -----------------------------------------------------------------------------
// World scene rendering + Entity glow outline + HUD
// -----------------------------------------------------------------------------

pub(in crate::game) fn outline(entity_id: u32) -> Option<u32> {
    let active = st::state(|s| s.esp || s.hunting);
    if !active {
        return None;
    }
    st::glow(entity_id)
}

pub(in crate::game) fn scene(game: &Game<'_>, view: &View, scene: &mut Scene) {
    let (esp, hunting, settings) = st::state(|s| (s.esp, s.hunting, s.settings_ref()));
    if !esp && !hunting {
        return;
    }
    let Some(at) = player_pos(game) else { return };
    let dim = dim_id(game);
    let labels_on = runtime::with(|rt| rt.registry.bool(mod_esp::ID, "labels"));
    let tracers_on = runtime::with(|rt| rt.registry.bool(mod_esp::ID, "tracers"));

    // 1. Mobs / Players
    if esp {
        let look = settings.look(st::Tab::Mobs);
        let me_id = game.player.as_ref().map(|p| p.entity_id);
        for m in &game.mobs {
            if m.removed || !m.alive() || Some(m.id as i32) == me_id {
                continue;
            }
            let pname = if m.kind.id == st::PLAYER { game.remote_player_name(m.id) } else { None };
            let hunt = settings.hunted.matches(&m.kind.id, pname);
            let show = settings.shown.matches(&m.kind.id, pname);
            if !show && !hunt {
                continue;
            }
            let col = if hunt { st::HUNTED } else { st::color(&m.kind.id, &m.kind.category) };
            let (lo, hi) = (m.bounds().min_position(), m.bounds().max_position());
            let (min, max) = ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]);
            if look.style.boxes() || hunt {
                scene.add(Shape::Outline { min, max, color: col, width: if hunt { 2.5 } else { 1.6 } }, true);
            }
            let mid = [(min[0] + max[0]) * 0.5, max[1] + 0.25, (min[2] + max[2]) * 0.5];
            if look.tracers || tracers_on {
                scene.add(Shape::Line { from: view.camera, to: mid, color: col, width: 1.3 }, true);
            }
            if look.labels && labels_on {
                let d = st::distance(at, mid).round() as i64;
                let nm = pname.map(str::to_owned).unwrap_or_else(|| entity_display_name(game, &m.kind.id));
                scene.labels.push(Label {
                    at: mid,
                    lines: vec![(format!("{nm} {d}m"), col)],
                    background: true,
                    scale: 1.0,
                });
            }
        }
    }

    // 2. Dropped items gated by ItemSource::Dropped
    if esp && settings.item_sources.allows_dropped() {
        let look = settings.look(st::Tab::Items);
        for d in &game.dropped {
            let id = d.stack.item.as_ref();
            let show = settings.shown.has_item(id);
            let hunt = settings.hunted.has_item(id);
            if !show && !hunt {
                continue;
            }
            let col = if hunt { st::HUNTED } else { st::thing_color(id) };
            let p = [d.position.x, d.position.y, d.position.z];
            if look.style.boxes() || hunt {
                scene.add(
                    Shape::Outline { min: [p[0] - 0.2, p[1], p[2] - 0.2], max: [p[0] + 0.2, p[1] + 0.4, p[2] + 0.2], color: col, width: 1.6 },
                    true,
                );
            }
            if look.labels && labels_on {
                let dist = st::distance(at, p).round() as i64;
                let mut text = game.pack.names.display_item(id);
                if d.stack.count > 1 {
                    text = format!("{text} x{}", d.stack.count);
                }
                scene.labels.push(Label {
                    at: [p[0], p[1] + 0.65, p[2]],
                    lines: vec![(format!("{text} {dist}m"), col)],
                    background: true,
                    scale: 1.0,
                });
            }
        }
    }

    // 3. Loaded Blocks + World-Seed Predicted Arbitrary Blocks (`SeedBlocks`)
    if esp {
        let look = settings.look(st::Tab::Blocks);
        st::state(|s| {
            for db in &s.drawn {
                let min = db.at.map(f64::from);
                let max = min.map(|v| v + 1.0);
                let col = if db.hunted { st::HUNTED } else { 0xFF40E0FF };
                scene.add(Shape::Outline { min, max, color: col, width: 1.8 }, true);
                if look.tracers || tracers_on {
                    scene.add(Shape::Line { from: view.camera, to: st::block_center(db.at), color: col, width: 1.2 }, true);
                }
                if look.labels && labels_on && let Some(lbl) = &db.name {
                    let d = st::distance(at, st::block_center(db.at)).round() as i64;
                    scene.labels.push(Label {
                        at: [min[0] + 0.5, max[1] + 0.2, min[2] + 0.5],
                        lines: vec![(format!("{lbl} {d}m"), col)],
                        background: true,
                        scale: 0.9,
                    });
                }
            }
            if settings.blocks_by_seed {
                let hits = s.seed_blocks.hits(at, |id| {
                    let b = format!("{}{id}", st::BLOCK_PREFIX);
                    (settings.shown.0.contains(&b), settings.hunted.0.contains(&b))
                });
                for h in hits.into_iter().take(blocks::BLOCKS_DRAWN) {
                    let min = h.pos.map(f64::from);
                    let max = min.map(|v| v + 1.0);
                    let col = if h.hunted { st::HUNTED } else { 0xC020D0FF };
                    scene.add(Shape::Outline { min, max, color: col, width: 1.5 }, true);
                    scene.add(Shape::Fill { min, max, color: (col & 0x00FF_FFFF) | 0x2600_0000 }, true);
                    if look.tracers || tracers_on {
                        scene.add(Shape::Line { from: view.camera, to: st::block_center(h.pos), color: col, width: 1.1 }, true);
                    }
                    if look.labels && labels_on {
                        let c = st::block_center(h.pos);
                        let d = st::distance(at, c).round() as i64;
                        scene.labels.push(Label {
                            at: [c[0], max[1] + 0.2, c[2]],
                            lines: vec![(format!("{} (seed) {d}m", pretty_id(&h.block_id)), col)],
                            background: true,
                            scale: 0.85,
                        });
                    }
                }
            }
        });
    }

    // 4. Structures + Biomes + Loot Chests + Librarian Marks
    if esp {
        let look_s = settings.look(st::Tab::Structures);
        let look_b = settings.look(st::Tab::Biomes);
        st::state(|s| {
            for (k_idx, kind) in st::STRUCTURES.iter().enumerate() {
                if kind.dimension != dim {
                    continue;
                }
                let id = st::structure_id(k_idx);
                let is_biome = st::is_biome_kind(k_idx);
                let shown = settings.shown.0.contains(&id) || settings.hunted.0.contains(&id);
                // Also render hidden item/book loot structure containers matching filter
                let loot_kind = st::is_hidden_kind(k_idx)
                    && ((st::is_item_kind(k_idx) && settings.item_sources.allows_kind_key(kind.key))
                        || (st::is_book_kind(k_idx) && settings.book_sources.allows_kind_key(kind.key)));
                if !shown && !loot_kind {
                    continue;
                }
                let col = if settings.hunted.0.contains(&id) { st::HUNTED } else { kind.color };
                for st_entry in s.laid.nearest(k_idx, at, settings.count) {
                    let p = kind.at(st_entry);
                    let look = if is_biome { look_b } else { look_s };
                    if !st::is_hidden_kind(k_idx) {
                        scene.add(Shape::Beam { base: [p[0], at[1] - 32.0, p[2]], height: 256.0, color: col }, true);
                        if look.tracers || tracers_on {
                            scene.add(Shape::Line { from: view.camera, to: p, color: col, width: 1.4 }, true);
                        }
                        if look.labels && labels_on {
                            let d = st::flat_distance(at, p).round() as i64;
                            scene.labels.push(Label {
                                at: [p[0], p[1].max(at[1]) + 2.0, p[2]],
                                lines: vec![(format!("{} {d}m", st::structure_label(kind.key)), col)],
                                background: true,
                                scale: 1.0,
                            });
                        }
                    }
                    // Render specific filtered loot chests inside structure
                    if let Some(chests) = &st_entry.chests {
                        let shown_items: Vec<&str> = settings.shown.items().into_iter().collect();
                        let shown_books: Vec<&str> = settings.shown.books().into_iter().collect();
                        for c in chests {
                            let has_item = c.chosen_items(&shown_items).next().is_some();
                            let has_book = c.chosen(&shown_books).next().is_some();
                            if !has_item && !has_book {
                                continue;
                            }
                            let cmin = c.at.map(f64::from);
                            let cmax = cmin.map(|v| v + 1.0);
                            scene.add(Shape::Outline { min: cmin, max: cmax, color: col, width: 2.0 }, true);
                            let cc = st::block_center(c.at);
                            if labels_on {
                                let d = st::distance(at, cc).round() as i64;
                                scene.labels.push(Label {
                                    at: [cc[0], cmax[1] + 0.3, cc[2]],
                                    lines: vec![(format!("Loot Chest {d}m"), col)],
                                    background: true,
                                    scale: 0.9,
                                });
                            }
                        }
                    }
                }
            }
            // Eye of ender guess
            if let Some(guess) = st::eye_guess(&s.eye_lines) {
                let p = [guess[0], 64.0, guess[1]];
                scene.add(Shape::Beam { base: [p[0], -64.0, p[2]], height: 384.0, color: 0xFFB48CFF }, true);
                if labels_on {
                    let d = st::flat_distance(at, p).round() as i64;
                    scene.labels.push(Label {
                        at: [p[0], at[1] + 2.0, p[2]],
                        lines: vec![(format!("Stronghold Guess {d}m"), 0xFFB48CFF)],
                        background: true,
                        scale: 1.0,
                    });
                }
            }
            // Librarians
            if settings.librarians && settings.book_sources.allows_librarians() {
                for mark in &s.books.marks {
                    scene.add(Shape::Outline { min: mark.bounds[0], max: mark.bounds[1], color: mark.color, width: 2.0 }, true);
                    if labels_on {
                        let mid = [(mark.bounds[0][0] + mark.bounds[1][0]) * 0.5, mark.bounds[1][1] + 0.35, (mark.bounds[0][2] + mark.bounds[1][2]) * 0.5];
                        scene.labels.push(Label {
                            at: mid,
                            lines: vec![(mark.label.clone(), mark.color)],
                            background: true,
                            scale: 0.95,
                        });
                    }
                }
            }
        });
    }

    // 5. Hunt nearest / pinned target Beam & Tracer
    if hunting {
        let (beam_on, tracer_on) = runtime::with(|rt| {
            (rt.registry.bool(mod_esp::HUNT_ID, "beam"), rt.registry.bool(mod_esp::HUNT_ID, "tracer"))
        });
        let target: Option<(String, [f64; 3], u32)> = st::state(|s| {
            if let Some(pin) = s.pin
                && let Some(place) = s.laid.place(pin)
                && st::STRUCTURES[pin.kind].dimension == dim
            {
                let p = st::STRUCTURES[pin.kind].at(place);
                return Some((st::structure_label(st::STRUCTURES[pin.kind].key), p, st::STRUCTURES[pin.kind].color));
            }
            s.targets.first().map(|t| (t.label.clone(), t.at, st::HUNTED))
        });
        if let Some((_, p, col)) = target {
            if beam_on {
                scene.add(Shape::Beam { base: [p[0], at[1] - 32.0, p[2]], height: 256.0, color: col }, true);
            }
            if tracer_on {
                scene.add(Shape::Line { from: view.camera, to: p, color: col, width: 2.0 }, true);
            }
        }
    }
}

pub(in crate::game) fn hud(game: &Game<'_>, batch: &mut HudBatch, corners: &mut Corners) {
    let (esp, hunting, flash, peek_active) = st::state(|s| (s.esp, s.hunting, s.flash.clone(), false));
    let _ = peek_active;
    if !esp && !hunting {
        return;
    }
    let Some(at) = player_pos(game) else { return };
    let dim = dim_id(game);

    // 1. Hunt compass in TopLeft corner
    let compass_on = runtime::with(|rt| rt.registry.bool(mod_esp::HUNT_ID, "compass"));
    if hunting && compass_on {
        let target: Option<(String, [f64; 3], u32)> = st::state(|s| {
            if let Some(pin) = s.pin
                && let Some(place) = s.laid.place(pin)
                && st::STRUCTURES[pin.kind].dimension == dim
            {
                let p = st::STRUCTURES[pin.kind].at(place);
                return Some((st::structure_label(st::STRUCTURES[pin.kind].key), p, st::STRUCTURES[pin.kind].color));
            }
            s.targets.first().map(|t| (t.label.clone(), t.at, st::HUNTED))
        });
        if let Some((label, to, col)) = target {
            let d = st::distance(at, to).round() as i64;
            let text = format!("{label}  {d}m");
            let tw = game.native_text_width(batch, &text);
            let w = tw + 30.0;
            let h = 20.0;
            let (x, y) = corners.place(Corner::TopLeft, w, h);
            game.native_fill(batch, [x, y, w, h], 0x9000_0000);
            let angle_rad = st::bearing(at, game.yaw, to).to_radians();
            let (cx, cy) = (x + 12.0, y + 10.0);
            let tip = [cx + angle_rad.sin() * 6.0, cy - angle_rad.cos() * 6.0];
            let l_ang = angle_rad + 2.4;
            let r_ang = angle_rad - 2.4;
            let left = [cx + l_ang.sin() * 5.0, cy - l_ang.cos() * 5.0];
            let right = [cx + r_ang.sin() * 5.0, cy - r_ang.cos() * 5.0];
            let abgr = rgba(((col >> 16) & 0xFF) as u8, ((col >> 8) & 0xFF) as u8, (col & 0xFF) as u8, 255);
            batch.fill_triangle(&game.gui.atlas, [tip, left, right], abgr);
            game.native_text(batch, &text, [x + 24.0, y + 6.0], col, true);
        }
    }

    // 2. End ship / milestone flash banner
    if let Some(fl) = flash {
        let tw = game.native_text_width(batch, &fl.text);
        let x = ((batch.width - tw) * 0.5).round();
        let y = 36.0;
        game.native_fill(batch, [x - 6.0, y - 3.0, tw + 12.0, 14.0], 0xB000_0000);
        game.native_text(batch, &fl.text, [x, y], if fl.good { 0xFF40FF60 } else { 0xFFFF5050 }, true);
    }

    // 3. Freecam Peek grid HUD panel
    PEEK.with_borrow(|peek| {
        if let Some(pk) = peek.as_ref() {
            let cols = 9;
            let cell = 18.0;
            let pad = 6.0;
            let pw = cols as f32 * cell + pad * 2.0;
            let ph = pk.rows as f32 * cell + pad * 2.0 + 14.0;
            let x = ((batch.width - pw) * 0.5).round();
            let y = ((batch.height - ph) * 0.5 + 48.0).round();
            game.native_fill(batch, [x, y, pw, ph], 0xD014_161C);
            game.native_text(batch, &pk.title, [x + pad, y + 4.0], 0xFFFF_D060, false);
            for (i, slot_opt) in pk.items.iter().take(cols * pk.rows).enumerate() {
                let sx = x + pad + (i % cols) as f32 * cell;
                let sy = y + 16.0 + (i / cols) as f32 * cell;
                game.native_fill(batch, [sx, sy, cell - 1.0, cell - 1.0], 0x6030_3440);
                if let Some(stack) = slot_opt {
                    game.draw_item(batch, stack, sx + 1.0, sy + 1.0);
                }
            }
        }
    });
}

// -----------------------------------------------------------------------------
// Chat commands: `.esp` / `.hunt`
// -----------------------------------------------------------------------------

pub(in crate::game) fn command(game: &mut Game<'_>, rest: &[&str]) -> Vec<String> {
    let sub = rest.first().map(|s| s.to_ascii_lowercase());
    match sub.as_deref() {
        None | Some("open" | "gui" | "picker") => {
            ask_window();
            vec!["Opening Seed ESP & Hunt picker.".into()]
        }
        Some("clear") => {
            st::state(|s| {
                s.change(|cfg| {
                    cfg.shown.0.clear();
                    cfg.hunted.0.clear();
                });
                s.blocks.reset();
                s.seed_blocks.reset(None, OVERWORLD, Vec::new());
                s.hunt.forget();
            });
            vec!["Cleared all Seed ESP & Hunt targets.".into()]
        }
        Some("unpin") => {
            st::state(|s| s.pin = None);
            vec!["Unpinned Hunt destination.".into()]
        }
        Some("byseed") => {
            let on = match rest.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("on" | "true" | "1") => Some(true),
                Some("off" | "false" | "0") => Some(false),
                _ => None,
            };
            let now = st::change(|cfg| {
                cfg.blocks_by_seed = on.unwrap_or(!cfg.blocks_by_seed);
                cfg.blocks_by_seed
            });
            sync_state_to_registry();
            vec![format!("Block search by world seed: {}.", if now { "ON" } else { "OFF" })]
        }
        Some("add" | "toggle" | "show") => {
            let Some(raw) = rest.get(1) else {
                return vec!["Use .esp add <id> (e.g. .esp add block:diamond_ore)".into()];
            };
            let candidate = if raw.contains(':') {
                (*raw).to_owned()
            } else {
                format!("{}{raw}", st::BLOCK_PREFIX)
            };
            let Some(norm) = st::normalize(&candidate).or_else(|| st::normalize(raw)) else {
                return vec![format!("Unknown target '{raw}'.")];
            };
            let on = st::change(|cfg| cfg.shown.toggle(&norm));
            save_settings(game, &st::settings().serialize());
            vec![format!("{}: {norm}", if on { "Showing" } else { "Hidden" })]
        }
        Some("hunt") => {
            let Some(raw) = rest.get(1) else {
                ask_window();
                return vec!["Opening Seed ESP & Hunt picker.".into()];
            };
            let Some(norm) = st::normalize(raw).or_else(|| st::normalize(&format!("{}{raw}", st::BLOCK_PREFIX))) else {
                return vec![format!("Unknown target '{raw}'.")];
            };
            let on = st::change(|cfg| cfg.hunted.toggle(&norm));
            save_settings(game, &st::settings().serialize());
            vec![format!("{}: {norm}", if on { "Hunting" } else { "Stopped hunting" })]
        }
        Some("sources") => {
            let kind = rest.get(1).map(|s| s.to_ascii_lowercase());
            let arg = rest.get(2).map(|s| s.to_ascii_lowercase());
            match (kind.as_deref(), arg.as_deref()) {
                (Some("items"), Some("all")) => {
                    st::change(|cfg| cfg.item_sources = ItemSources::all());
                    vec!["Item search sources: all.".into()]
                }
                (Some("items"), Some("none")) => {
                    st::change(|cfg| cfg.item_sources = ItemSources::none());
                    vec!["Item search sources: none.".into()]
                }
                (Some("items"), Some(src)) => {
                    if let Some(found) = ItemSource::ALL.iter().copied().find(|s| s.key() == src) {
                        let on = st::change(|cfg| cfg.item_sources.toggle(found));
                        vec![format!("Item source '{}': {}.", found.label(), if on { "ON" } else { "OFF" })]
                    } else {
                        vec![format!("Unknown item source '{src}'.")]
                    }
                }
                (Some("books"), Some("all")) => {
                    st::change(|cfg| cfg.book_sources = BookSources::all());
                    vec!["Book search sources: all.".into()]
                }
                (Some("books"), Some("none")) => {
                    st::change(|cfg| cfg.book_sources = BookSources::none());
                    vec!["Book search sources: none.".into()]
                }
                (Some("books"), Some(src)) => {
                    if let Some(found) = BookSource::ALL.iter().copied().find(|s| s.key() == src) {
                        let on = st::change(|cfg| cfg.book_sources.toggle(found));
                        vec![format!("Book source '{}': {}.", found.label(), if on { "ON" } else { "OFF" })]
                    } else {
                        vec![format!("Unknown book source '{src}'.")]
                    }
                }
                _ => vec!["Use .esp sources <items|books> <all|none|source_id>".into()],
            }
        }
        _ => {
            runtime::with(|rt| {
                rt.registry.notify(NoticeKind::Info, ".esp [open|add <id>|hunt <id>|byseed <on|off>|sources ...|clear]");
            });
            vec!["Use .esp [open|add <id>|hunt <id>|byseed <on|off>|sources <items|books> <id>|clear]".into()]
        }
    }
}
