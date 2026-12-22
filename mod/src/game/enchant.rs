//! Enchant Reveal, the game side: cracks the enchanting XP seed, renders all predicted
//! enchantments beside the Enchanting Table, guards uncracked clicks, and optionally auto-probes
//! distinct enchantable items from inventory through slot 0 (`ENCHANT_INPUT = 600`) to lock onto
//! the exact XP seed rapidly, then puts your original item right back.
//! Added as `crate::game::mors_enchant`.

use super::Game;
use super::stations::Kind;
use ::mors::core::modules::enchant_reveal::{self as en, MAX_SHOWN_SEEDS, ProbePhase, Tracker};
use ::mors::core::runtime;
use horizon_client::hud::HudBatch;
use horizon_client::items::ItemStack;
use horizon_client::menu::Input;
use horizon_client::stations::{self, hover_name};
use horizon_core::random::LegacyRandom;
use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex, OnceLock};

const ENCHANT_INPUT: usize = 600;
const PANEL_WIDTH: f32 = 176.0;
const LINE: f32 = 10.0;
const PAD: f32 = 4.0;

type Ench = (Arc<str>, u32);

#[derive(Clone, PartialEq)]
struct Seen {
    low: i32,
    pos: [i32; 3],
    item: ItemStack,
    costs: [i32; 3],
    clues: [Option<Ench>; 3],
    known: Vec<i32>,
}

struct Shown {
    seen: Seen,
    costs: [i32; 3],
    lists: [Vec<(Ench, usize)>; 3],
    seeds: usize,
    certain: bool,
    hint: Option<(String, usize)>,
}

static KNOWN_SEEDS: OnceLock<Mutex<Vec<i32>>> = OnceLock::new();

fn known_lock() -> &'static Mutex<Vec<i32>> {
    KNOWN_SEEDS.get_or_init(|| Mutex::new(Vec::new()))
}

thread_local! {
    static TRACK: RefCell<Tracker<Seen>> = RefCell::new(Tracker::default());
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    static SHELVES: Cell<Option<([i32; 3], i32)>> = const { Cell::new(None) };
}

pub(in crate::game) fn server_tick(game: &mut Game<'_>) {
    if game.serving.is_some()
        && let Some(host) = game.lan.as_ref()
    {
        let seeds: Vec<i32> = host.hub.guests.iter().map(|g| g.xp_seed).collect();
        *known_lock().lock().unwrap_or_else(|e| e.into_inner()) = seeds;
    } else if game.integrated.is_some() {
        *known_lock().lock().unwrap_or_else(|e| e.into_inner()) = vec![game.level.xp_seed];
    }
}

fn known_seeds(game: &Game<'_>) -> Vec<i32> {
    if game.integrated.is_some() || game.serving.is_some() {
        let mut out = known_lock().lock().unwrap_or_else(|e| e.into_inner()).clone();
        if !out.contains(&game.level.xp_seed) {
            out.push(game.level.xp_seed);
        }
        out
    } else {
        Vec::new()
    }
}

fn costs(game: &Game<'_>, seed: i32, bookcases: i32, stack: &ItemStack) -> [i32; 3] {
    let e = &game.stations().enchantments;
    let mut random = LegacyRandom::new(i64::from(seed));
    let mut out = [0; 3];
    for (i, c) in out.iter_mut().enumerate() {
        *c = e.enchantment_cost_of(&mut random, i, bookcases, stack);
        if *c < i as i32 + 1 {
            *c = 0;
        }
    }
    out
}

fn outcome(game: &Game<'_>, seed: i32, bookcases: i32, item: &ItemStack) -> ([i32; 3], [Option<Ench>; 3]) {
    let c = costs(game, seed, bookcases, item);
    let e = &game.stations().enchantments;
    let clues = std::array::from_fn(|i| stations::enchant_clue(e, game.items(), seed, i, c[i], item));
    (c, clues)
}

fn fit(game: &Game<'_>, seen: &Seen, bookcases: &[i32], seed: i32) -> Option<i32> {
    let b = bookcases.iter().copied().find(|&b| costs(game, seed, b, &seen.item) == seen.costs)?;
    let e = &game.stations().enchantments;
    (0..3)
        .all(|i| stations::enchant_clue(e, game.items(), seed, i, seen.costs[i], &seen.item) == seen.clues[i])
        .then_some(b)
}

fn hint(game: &Game<'_>, seen: &Seen, seeds: &[i32], shelves: &[i32]) -> Option<(String, usize)> {
    let e = &game.stations().enchantments;
    let mut items: Vec<&ItemStack> = Vec::new();
    for stack in game.inventory.iter().flatten() {
        if stack.item != seen.item.item
            && !items.iter().any(|i| i.item == stack.item)
            && stations::is_enchantable(e, stack)
        {
            items.push(stack);
        }
    }
    if items.is_empty() {
        return None;
    }
    let with: Vec<(i32, i32)> = seeds.iter().map(|&s| (s, fit(game, seen, shelves, s).unwrap_or(shelves[0]))).collect();
    let probes: Vec<Vec<_>> =
        items.iter().map(|item| with.iter().map(|&(s, b)| outcome(game, s, b, item)).collect()).collect();
    let (i, worst) = en::best_probe(&probes)?;
    Some((hover_name(&game.pack.names, items[i]), worst))
}

fn take_offers(game: &Game<'_>, seen: &Seen) -> Shown {
    let known = &seen.known;
    let counted = game.count_bookshelves(seen.pos).min(15);
    let mut tries = vec![vec![counted]];
    if let Some((pos, b)) = SHELVES.get()
        && pos == seen.pos
        && b != counted
    {
        tries.push(vec![b]);
    }
    let all_shelves: Vec<i32> = (0..=15).filter(|&b| b != counted).collect();
    if !all_shelves.is_empty() {
        tries.push(all_shelves);
    }

    let mut shelves = tries[0].clone();
    TRACK.with_borrow_mut(|t| {
        if t.seeds().is_empty() || seen.known.iter().any(|&k| en::low(k) == seen.low) {
            let mut took = false;
            for tr in &tries {
                if t.try_take(seen.low, known, |s| fit(game, seen, tr, s).is_some()) {
                    shelves = tr.clone();
                    took = true;
                    break;
                }
            }
            if !took {
                t.take(seen.low, known, |s| fit(game, seen, &tries[0], s).is_some());
            }
        } else {
            let mut narrowed = false;
            for tr in &tries {
                if t.try_take(seen.low, known, |s| fit(game, seen, tr, s).is_some()) {
                    shelves = tr.clone();
                    narrowed = true;
                    break;
                }
            }
            if !narrowed {
                // Contradiction against old candidates: rescan with live offers.
                for tr in &tries {
                    t.take(seen.low, known, |s| fit(game, seen, tr, s).is_some());
                    if !t.seeds().is_empty() {
                        shelves = tr.clone();
                        break;
                    }
                }
            }
        }

        let seeds = t.seeds();
        let mut counts: Vec<i32> = seeds.iter().filter_map(|&s| fit(game, seen, &shelves, s)).collect();
        counts.sort_unstable();
        counts.dedup();
        if let &[b] = &counts[..] {
            SHELVES.set(Some((seen.pos, b)));
        }

        let e = &game.stations().enchantments;
        let mut lists: [Vec<(Ench, usize)>; 3] = Default::default();
        if !seeds.is_empty() && seeds.len() <= MAX_SHOWN_SEEDS {
            for (i, list) in lists.iter_mut().enumerate() {
                if seen.costs[i] > 0 {
                    let per_seed: Vec<Vec<Ench>> = seeds
                        .iter()
                        .map(|&s| stations::enchantment_list(e, game.items(), s, i, seen.costs[i], &seen.item))
                        .collect();
                    *list = en::summarize(&per_seed);
                }
            }
        }
        let certain = t.certain();
        let hint = if !certain && seeds.len() > 1 && seeds.len() <= MAX_SHOWN_SEEDS {
            hint(game, seen, seeds, &shelves)
        } else {
            None
        };
        Shown { seen: seen.clone(), costs: seen.costs, lists, seeds: seeds.len(), certain, hint }
    })
}

fn seen_now(game: &Game<'_>) -> Option<Seen> {
    let s = game.station.as_ref().filter(|s| s.kind == Kind::Enchanting)?;
    let item = s.inputs.first().cloned().flatten()?;
    if s.offers.costs.iter().all(|&c| c <= 0) {
        return None;
    }
    Some(Seen {
        low: en::low(game.level.xp_seed),
        pos: s.pos,
        item,
        costs: s.offers.costs,
        clues: s.offers.clues.clone(),
        known: known_seeds(game),
    })
}

fn locked_now(game: &Game<'_>, seen: &Seen) -> bool {
    let guard = runtime::with(|rt| rt.registry.is_on(en::ID) && rt.registry.bool(en::ID, "guard"));
    SHOWN.with_borrow(|shown| match shown {
        Some(sh) if sh.seen == *seen => en::locks(guard, true, sh.seeds, sh.certain),
        _ => en::locks(guard, false, 0, false),
    })
}

pub(in crate::game) fn locked(game: &Game<'_>, _button: usize) -> bool {
    let on = runtime::with(|rt| rt.registry.is_on(en::ID));
    if !on {
        return false;
    }
    let probing = runtime::with(|rt| !matches!(rt.modules.enchant_reveal.probe, ProbePhase::Idle));
    if probing {
        return true;
    }
    seen_now(game).is_some_and(|seen| locked_now(game, &seen))
}

fn forget() {
    TRACK.with_borrow_mut(|t| t.forget_offers());
    SHOWN.with_borrow_mut(|s| *s = None);
}

fn swap_table_with_slot(game: &mut Game<'_>, inv_slot: usize) -> bool {
    if game.carried.is_some() {
        return false;
    }
    if !crate::game::mors_sort::tweak_click(game, ENCHANT_INPUT, 0, Input::Pickup) {
        return false;
    }
    if !crate::game::mors_sort::tweak_click(game, inv_slot, 0, Input::Pickup) {
        if game.carried.is_some() {
            crate::game::mors_sort::tweak_click(game, ENCHANT_INPUT, 0, Input::Pickup);
        }
        return false;
    }
    if game.carried.is_some() {
        crate::game::mors_sort::tweak_click(game, ENCHANT_INPUT, 0, Input::Pickup);
    }
    true
}

/// Auto-probe state machine: rapidly cycles distinct enchantable inventory items into slot 0
/// when the XP seed isn't cracked yet, then immediately restores your original item into slot 0.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let (on, auto_probe, probe_delay) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(en::ID), r.bool(en::ID, "auto_probe"), r.int(en::ID, "probe_delay").clamp(1, 10) as u32)
    });
    if !on || !auto_probe {
        runtime::with(|rt| rt.modules.enchant_reveal.probe = ProbePhase::Idle);
        return;
    }
    let Some(station_open) = game.station.as_ref().filter(|s| s.kind == Kind::Enchanting) else {
        runtime::with(|rt| rt.modules.enchant_reveal.probe = ProbePhase::Idle);
        return;
    };
    if game.carried.is_some() {
        return;
    }

    let table_pos = station_open.pos;
    let table_costs = station_open.offers.costs;
    let low = en::low(game.level.xp_seed);

    let phase = runtime::with(|rt| rt.modules.enchant_reveal.probe.clone());
    match phase {
        ProbePhase::Idle => {
            let already_probed = runtime::with(|rt| rt.modules.enchant_reveal.probed_for_low == Some(low));
            if already_probed {
                return;
            }
            let Some(seen) = seen_now(game) else { return };
            // Wait until the current item settles into TRACK first.
            let settled_now = TRACK.with_borrow(|t| !t.seeds().is_empty());
            if !settled_now {
                return;
            }
            let (certain, seeds_count) = TRACK.with_borrow(|t| (t.certain(), t.seeds().len()));
            if certain || seeds_count <= 1 {
                return;
            }
            // Collect distinct enchantable items in inventory to cycle through slot 0.
            let e = &game.stations().enchantments;
            let mut seen_types = vec![seen.item.item.clone()];
            let mut slots = Vec::new();
            for i in 0..36usize {
                if let Some(st) = game.stack_in(i)
                    && stations::is_enchantable(e, st)
                    && !seen_types.iter().any(|t| t == &st.item)
                {
                    seen_types.push(st.item.clone());
                    slots.push(i);
                }
            }
            if slots.is_empty() {
                return;
            }
            let first = slots.remove(0);
            if swap_table_with_slot(game, first) {
                forget();
                runtime::with(|rt| {
                    rt.modules.enchant_reveal.probe = ProbePhase::Cycling {
                        original_at_slot: first,
                        pending_slots: slots,
                        cooldown: probe_delay,
                        anchor_signature: (low, table_pos, table_costs),
                    };
                });
            }
        }
        ProbePhase::Cycling { original_at_slot, mut pending_slots, cooldown, anchor_signature } => {
            if anchor_signature.0 != low || anchor_signature.1 != table_pos {
                // Table or XP seed changed: restore original immediately.
                if swap_table_with_slot(game, original_at_slot) {
                    forget();
                    runtime::with(|rt| rt.modules.enchant_reveal.probe = ProbePhase::Idle);
                }
                return;
            }
            if cooldown > 0 {
                runtime::with(|rt| {
                    if let ProbePhase::Cycling { cooldown: c, .. } = &mut rt.modules.enchant_reveal.probe {
                        *c = c.saturating_sub(1);
                    }
                });
                return;
            }
            // Let current offers register & narrow seeds!
            if let Some(seen) = seen_now(game) {
                let shown = take_offers(game, &seen);
                let certain = shown.certain || shown.seeds <= 1;
                SHOWN.with_borrow_mut(|s| *s = Some(shown));
                if certain || pending_slots.is_empty() {
                    if swap_table_with_slot(game, original_at_slot) {
                        forget();
                        runtime::with(|rt| {
                            rt.modules.enchant_reveal.probe = ProbePhase::Idle;
                            rt.modules.enchant_reveal.probed_for_low = Some(low);
                        });
                    } else {
                        runtime::with(|rt| {
                            rt.modules.enchant_reveal.probe = ProbePhase::Restoring { original_at_slot };
                        });
                    }
                    return;
                }
            } else if pending_slots.is_empty() {
                if swap_table_with_slot(game, original_at_slot) {
                    forget();
                    runtime::with(|rt| {
                        rt.modules.enchant_reveal.probe = ProbePhase::Idle;
                        rt.modules.enchant_reveal.probed_for_low = Some(low);
                    });
                }
                return;
            }

            // Pick next distinct probe (preferring best_probe when narrow enough).
            let seeds_left = TRACK.with_borrow(|t| t.seeds().to_vec());
            let next_idx = if seeds_left.len() > 1 && seeds_left.len() <= MAX_SHOWN_SEEDS {
                let shelves_guess = SHELVES
                    .get()
                    .filter(|(p, _)| *p == table_pos)
                    .map(|(_, b)| b)
                    .unwrap_or_else(|| game.count_bookshelves(table_pos).min(15));
                let probes: Vec<Vec<_>> = pending_slots
                    .iter()
                    .filter_map(|&sl| game.stack_in(sl))
                    .map(|st| seeds_left.iter().map(|&s| outcome(game, s, shelves_guess, st)).collect())
                    .collect();
                en::best_probe(&probes).map(|(i, _)| i).unwrap_or(0)
            } else {
                0
            };
            let next_slot = pending_slots.remove(next_idx.min(pending_slots.len() - 1));
            // Restore original into table first, or swap next_slot directly? To keep original
            // tracked at a single inventory slot `original_at_slot`, swap current table item back
            // to `prev_probe` OR even simpler: swap `next_slot` directly with `original_at_slot`?
            // Wait: we put original into `original_at_slot` on step 0, so restoring table -> `last_probe`
            // is needed unless we move `original` with us. Keeping `original_at_slot` fixed:
            // put current probe back in `next_slot`? No, clicking `600` <-> `original_at_slot` restores original to `600`,
            // then `600` <-> `next_slot` puts original in `next_slot` and `next_slot` in `600`!
            if swap_table_with_slot(game, original_at_slot) && swap_table_with_slot(game, next_slot) {
                forget();
                runtime::with(|rt| {
                    rt.modules.enchant_reveal.probe = ProbePhase::Cycling {
                        original_at_slot: next_slot,
                        pending_slots,
                        cooldown: probe_delay,
                        anchor_signature,
                    };
                });
            } else {
                runtime::with(|rt| {
                    rt.modules.enchant_reveal.probe = ProbePhase::Restoring { original_at_slot };
                });
            }
        }
        ProbePhase::Restoring { original_at_slot } => {
            if swap_table_with_slot(game, original_at_slot) {
                forget();
                runtime::with(|rt| {
                    rt.modules.enchant_reveal.probe = ProbePhase::Idle;
                    rt.modules.enchant_reveal.probed_for_low = Some(low);
                });
            }
        }
    }
}

pub(in crate::game) fn draw(game: &Game<'_>, batch: &mut HudBatch) {
    let (on, show_all) = runtime::with(|rt| (rt.registry.is_on(en::ID), rt.registry.bool(en::ID, "show_all")));
    if !on {
        return forget();
    }
    let Some(seen) = seen_now(game) else {
        return forget();
    };
    if TRACK.with_borrow_mut(|t| t.settle(seen.clone())) {
        let shown = take_offers(game, &seen);
        SHOWN.with_borrow_mut(|s| *s = Some(shown));
    }
    let lock = locked_now(game, &seen);
    SHOWN.with_borrow(|shown| {
        if let Some(shown) = shown {
            panel(game, batch, shown, lock, show_all);
        }
    });
}

fn panel(game: &Game<'_>, batch: &mut HudBatch, shown: &Shown, locked: bool, show_all: bool) {
    let e = &game.stations().enchantments;
    let mut lines: Vec<(String, u32)> = vec![("Enchant Reveal".into(), 0xFFFF_FF55)];
    let listed = show_all && shown.seeds > 0 && shown.seeds <= MAX_SHOWN_SEEDS;
    for i in 0..3 {
        let cost = shown.costs[i];
        if cost <= 0 {
            continue;
        }
        lines.push((format!("Slot {} (Lv {cost}):", i + 1), 0xFF80_FF20));
        if !listed {
            continue;
        }
        if shown.lists[i].is_empty() {
            lines.push(("  (none)".into(), 0xFFA0_A0A0));
        }
        for ((id, level), n) in &shown.lists[i] {
            let (name, _) = e.full_name(id, *level);
            if *n == shown.seeds {
                lines.push((format!("  {name}"), 0xFFFF_FFFF));
            } else {
                lines.push((format!("  {name} ? ({n}/{})", shown.seeds), 0xFF9A_9AC8));
            }
        }
    }
    match shown.seeds {
        0 => lines.push(("No seed fits offers".into(), 0xFFA0_A0A0)),
        n if n > MAX_SHOWN_SEEDS => lines.push((format!("{n} seeds fit: cycle items to narrow"), 0xFFA0_A0A0)),
        _ if shown.certain => lines.push(("XP seed cracked (exact)".into(), 0xFF55_FF55)),
        n => {
            lines.push((format!("{n} seeds remain"), 0xFFA0_A0A0));
            match &shown.hint {
                Some((name, worst)) => lines.push((format!("Probe: {name} (<={worst})"), 0xFF55_FFFF)),
                None => lines.push(("Try another item or move a bookshelf".into(), 0xFFA0_A0A0)),
            }
        }
    }
    if locked {
        lines.push(("Locked until XP seed is exact".into(), 0xFFFF_5555));
    }

    let w = lines.iter().map(|(t, _)| game.native_text_width(batch, t)).fold(0.0, f32::max) + 2.0 * PAD;
    let h = lines.len() as f32 * LINE + 2.0 * PAD - 1.0;
    let (ox, oy) = game.inventory_origin(batch);
    let right = ox + PANEL_WIDTH + 4.0;
    let x = if right + w <= batch.width - 2.0 { right } else { (ox - 4.0 - w).max(2.0) };
    let y = oy.max(2.0);
    game.native_fill(batch, [x - 1.0, y - 1.0, w + 2.0, h + 2.0], 0xFF50_00FF);
    game.native_fill(batch, [x, y, w, h], 0xF010_0010);
    for (k, (text, argb)) in lines.iter().enumerate() {
        game.native_text(batch, text, [x + PAD, y + PAD + k as f32 * LINE], *argb, true);
    }
}
