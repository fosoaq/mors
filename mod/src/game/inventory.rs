// Inventory modules, the game side: Auto Armor, Offhand, Auto Replenish, Chest Stealer. Added as
// `game::remote::mors_inventory`, inside the server client's module (the open menu's name). Every
// move is the game's own slot clicks (`tweak_click`), so the server sees a player's clicks.
use crate::game::{Game, Screen};
use ::mors::core::modules::{
    auto_armor as aa, auto_mend as am, auto_replenish as ar, auto_totem, chest_stealer as cs, chest_swap,
    inventory_tweaks as it, offhand as oh,
};
use ::mors::core::runtime;
use horizon_client::items::ItemStack;
use horizon_client::menu::Input;

const HOTBAR: usize = 9;
const SLOTS: usize = 36;
const ARMOR: usize = 500;
const OFFHAND: usize = 504;
const CONTAINER: usize = 300;

fn item(s: &ItemStack) -> String {
    s.item.to_string()
}

/// The open menu is the player's own (nothing opened, or the inventory screen).
fn own_menu(game: &Game<'_>) -> bool {
    game.container.is_none()
        && game.station.is_none()
        && game.remote.as_ref().is_none_or(|r| r.menu.as_ref().is_none_or(|(_, name)| name == "inventory"))
        && matches!(game.screen, Screen::Playing | Screen::Inventory)
        && game.carried.is_none()
}

fn listed(list: &[String], item: &str) -> bool {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    list.iter().any(|l| {
        let l = l.trim();
        l == item || l.strip_prefix("minecraft:").unwrap_or(l) == short
    })
}

/// Moves the stack in `from` onto `to` (merging, or swapping what is there back into `from`).
fn put(game: &mut Game<'_>, from: usize, to: usize) -> bool {
    crate::game::mors_sort::tweak_click(game, from, 0, Input::Pickup)
        && crate::game::mors_sort::tweak_click(game, to, 0, Input::Pickup)
        && {
            if game.carried.is_some() {
                crate::game::mors_sort::tweak_click(game, from, 0, Input::Pickup);
            }
            true
        }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    if game.player.is_none()
        || game.title.is_some()
        || game.spectator()
        || matches!(game.screen, Screen::Dead | Screen::Win)
    {
        return;
    }
    runtime::with(|rt| {
        let m = &mut rt.modules;
        m.armor_since = m.armor_since.saturating_add(1);
        m.replenish_since = m.replenish_since.saturating_add(1);
        m.offhand_since = m.offhand_since.saturating_add(1);
        m.mend_since = m.mend_since.saturating_add(1);
    });
    chest_stealer(game);
    sort(game);
    if !settled(game) {
        return;
    }
    auto_smelter(game);
    auto_brewer(game);
    auto_crafter(game);
    item_scroller(game);
    if !game.creative {
        chest_swap_tick(game);
        auto_armor(game);
        auto_mend(game);
        offhand(game);
    }
    auto_replenish(game);
    auto_drop(game);
}

/// Inventory Tweaks: a middle click over the inventory screen starts a sort.
pub(in crate::game) fn middle_click(game: &Game<'_>, button: i32) {
    if button != 2 || !matches!(game.screen, Screen::Inventory) {
        return;
    }
    let creative = game.creative;
    runtime::with(|rt| {
        let r = &rt.registry;
        if r.is_on(it::ID) && r.bool(it::ID, "sort") && !(creative && r.bool(it::ID, "no_creative")) {
            rt.modules.inventory_tweaks.sorting = 200;
        }
    });
}

/// Inventory Tweaks: one move of a sort under way, while the inventory stays open.
fn sort(game: &mut Game<'_>) {
    let (sorting, by, hotbar, delay) = runtime::with(|rt| {
        let r = &rt.registry;
        let t = &mut rt.modules.inventory_tweaks;
        t.wait = t.wait.saturating_sub(1);
        (
            if t.wait == 0 { t.sorting } else { 0 },
            r.choice(it::ID, "sort_by"),
            r.bool(it::ID, "sort_hotbar"),
            r.int(it::ID, "sort_delay") as u32,
        )
    });
    if sorting == 0 {
        return;
    }
    if !own_menu(game) || !matches!(game.screen, Screen::Inventory) {
        runtime::with(|rt| rt.modules.inventory_tweaks.sorting = 0);
        return;
    }
    let first = if hotbar { 0 } else { HOTBAR };
    let slots: Vec<it::Slot> = (first..SLOTS).map(|i| game.stack_in(i).map(|s| (item(s), s.count))).collect();
    match it::next_swap(&slots, by) {
        Some((from, to)) => {
            put(game, first + from, first + to);
            runtime::with(|rt| {
                let t = &mut rt.modules.inventory_tweaks;
                t.sorting -= 1;
                t.wait = delay;
            });
        }
        None => runtime::with(|rt| rt.modules.inventory_tweaks.sorting = 0),
    }
}

/// Inventory Tweaks: listed items thrown out, a stack a tick.
fn auto_drop(game: &mut Game<'_>) {
    let (on, list, hotbar, full) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(it::ID), r.list(it::ID, "drop").to_vec(), r.bool(it::ID, "drop_hotbar"), r.bool(it::ID, "drop_full"))
    });
    if !on || list.is_empty() || !own_menu(game) {
        return;
    }
    let first = if hotbar { 0 } else { HOTBAR };
    let slot = (first..SLOTS).find(|&i| {
        game.stack_in(i)
            .is_some_and(|s| listed(&list, &item(s)) && (!full || s.count >= s.max_stack_size(game.items())))
    });
    if let Some(slot) = slot {
        crate::game::mors_sort::tweak_click(game, slot, 1, Input::Throw);
    }
}

/// Inventory Tweaks' XCarry: the inventory's close is never sent.
pub(in crate::game) fn xcarry(packet: &horizon_protocol::packets::play::Serverbound) -> bool {
    matches!(packet, horizon_protocol::packets::play::Serverbound::ContainerClose(c) if c.container == 0)
        && runtime::with(|rt| rt.registry.is_on(it::ID) && rt.registry.bool(it::ID, "xcarry"))
}

/// Ticks the inventory must stay unchanged before Auto Armor, Offhand or Auto Replenish click.
const STILL: u32 = 3;

/// Whether the inventory (every slot, the armor, the off hand, the hand's stack) has stayed the
/// same for `STILL` ticks.
fn settled(game: &Game<'_>) -> bool {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut add = |s: Option<&ItemStack>| {
        s.map(|s| (item(s), s.count, s.damage)).hash(&mut h);
    };
    for i in 0..SLOTS {
        add(game.stack_in(i));
    }
    for a in &game.armor {
        add(a.as_ref());
    }
    add(game.offhand.as_ref());
    add(game.carried.as_ref());
    let print = h.finish();
    runtime::with(|rt| {
        let m = &mut rt.modules;
        if m.inv_print == print {
            m.inv_still = m.inv_still.saturating_add(1);
        } else {
            m.inv_print = print;
            m.inv_still = 0;
        }
        m.inv_still >= STILL
    })
}

fn piece(game: &Game<'_>, s: &ItemStack) -> aa::Piece {
    let max = horizon_items::durability::stack_max_damage(game.items(), s);
    let enchants =
        ["protection", "blast_protection", "fire_protection", "projectile_protection", "unbreaking", "mending"]
            .iter()
            .map(|e| ((*e).to_owned(), s.enchantment_level(&format!("minecraft:{e}"))))
            .filter(|(_, l)| *l > 0)
            .collect();
    aa::Piece {
        item: item(s),
        enchants,
        binding: s.enchantment_level("minecraft:binding_curse") > 0,
        left: if max == 0 { 1.0 } else { max.saturating_sub(s.damage) as f32 / max as f32 },
    }
}

/// Auto Armor: one piece a turn, the best one carried for each slot.
fn auto_armor(game: &mut Game<'_>) {
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(aa::ID),
            r.choice(aa::ID, "prefer"),
            r.int(aa::ID, "delay") as u32,
            r.bool(aa::ID, "blast_leggings"),
            r.bool(aa::ID, "avoid_curses"),
            r.bool(aa::ID, "ignore_elytra"),
            r.bool(aa::ID, "anti_break"),
            r.bool(aa::ID, "inventory_only"),
            rt.modules.armor_since,
        )
    });
    let (on, prefer, delay, blast, curses, elytra, anti_break, inventory_only, since) = o;
    if !on || since <= delay || !own_menu(game) || (inventory_only && game.screen != Screen::Inventory) {
        return;
    }
    for k in 0..4 {
        let worn = game.armor[k].as_ref().map(|s| piece(game, s));
        if worn.as_ref().is_some_and(|p| p.binding || (elytra && k == 1 && p.item == "minecraft:elytra")) {
            continue;
        }
        if anti_break && worn.as_ref().is_some_and(|p| p.left < 0.05) {
            if crate::game::mors_sort::tweak_click(game, ARMOR + k, 0, Input::QuickMove) {
                runtime::with(|rt| rt.modules.armor_since = 0);
            }
            return;
        }
        let now = worn.as_ref().and_then(|p| aa::score(p, k, prefer, blast, false, false)).unwrap_or(0);
        let best = (0..SLOTS)
            .filter_map(|i| {
                let s = game.stack_in(i)?;
                (aa::slot_of(&item(s)) == Some(k)).then(|| (i, piece(game, s)))
            })
            .filter(|(_, p)| !(k == 1 && p.item == "minecraft:elytra"))
            .filter_map(|(i, p)| aa::score(&p, k, prefer, blast, curses, anti_break).map(|sc| (i, sc)))
            .filter(|&(_, sc)| sc > now)
            .max_by_key(|&(_, sc)| sc);
        if let Some((from, _)) = best {
            if put(game, from, ARMOR + k) {
                runtime::with(|rt| rt.modules.armor_since = 0);
            }
            return;
        }
    }
}

/// Chest Swap: the chestplate and an elytra trade places once, then the module turns off.
fn chest_swap_tick(game: &mut Game<'_>) {
    if !runtime::with(|rt| rt.registry.is_on(chest_swap::ID)) {
        return;
    }
    runtime::with(|rt| {
        if let Some(i) = rt.registry.index(chest_swap::ID) {
            rt.registry.set_on(i, false);
        }
    });
    if !own_menu(game) {
        return;
    }
    let wearing_elytra = game.armor[1].as_ref().is_some_and(|s| item(s) == "minecraft:elytra");
    let from = if wearing_elytra {
        // The best chestplate carried.
        (0..SLOTS)
            .filter_map(|i| {
                let s = game.stack_in(i)?;
                (aa::slot_of(&item(s)) == Some(1) && item(s) != "minecraft:elytra")
                    .then(|| (i, aa::score(&piece(game, s), 1, "protection", false, true, false).unwrap_or(0)))
            })
            .max_by_key(|&(_, sc)| sc)
            .map(|(i, _)| i)
    } else {
        (0..SLOTS).find(|&i| game.stack_in(i).is_some_and(|s| item(s) == "minecraft:elytra"))
    };
    if let Some(from) = from {
        put(game, from, ARMOR + 1);
    }
}

/// A stack with Mending that has damage to mend.
fn mendable(s: &ItemStack) -> bool {
    s.damage > 0 && s.enchantment_level("minecraft:mending") > 0
}

/// Auto Mend: a damaged Mending item into the off hand; mended, the next one takes its place.
fn auto_mend(game: &mut Game<'_>) {
    let (on, force, auto_off, skip, offhand_on, totem_on, since) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(am::ID),
            r.bool(am::ID, "force"),
            r.bool(am::ID, "auto_off"),
            r.list(am::ID, "skip").to_vec(),
            r.is_on(oh::ID),
            r.is_on(auto_totem::ID),
            rt.modules.mend_since,
        )
    });
    if !on || since <= 2 || game.station.is_some() || game.carried.is_some() {
        return;
    }
    let held = game.offhand.as_ref();
    if held.is_some_and(mendable) {
        return;
    }
    if held.is_some_and(|s| item(s) == "minecraft:totem_of_undying") && totem_on {
        return;
    }
    let next = (0..SLOTS)
        .filter(|&i| i != game.selected)
        .find(|&i| game.stack_in(i).is_some_and(|s| mendable(s) && !listed(&skip, &item(s))));
    let Some(from) = next else {
        if auto_off {
            runtime::with(|rt| {
                if let Some(i) = rt.registry.index(am::ID) {
                    rt.registry.set_on(i, false);
                    rt.registry.notify(
                        ::mors::core::NoticeKind::Info,
                        ::mors::core::lang::tr("Auto Mend: everything is mended").into_owned(),
                    );
                }
            });
        }
        return;
    };
    // The off hand's item (mended, or another) goes where the next one was.
    if held.is_some() && !held.is_some_and(|s| s.enchantment_level("minecraft:mending") > 0) && !(force || !offhand_on)
    {
        return;
    }
    if crate::game::mors_sort::tweak_click(game, from, 40, Input::Swap) {
        runtime::with(|rt| rt.modules.mend_since = 0);
    }
}

/// Offhand: the chosen item into the off hand (Auto Totem's totem comes first).
fn offhand(game: &mut Game<'_>) {
    let sword = game.held().is_some_and(|s| item(s).ends_with("_sword"));
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(oh::ID),
            oh::wanted(r.choice(oh::ID, "item"), r.bool(oh::ID, "sword_gap"), sword),
            r.bool(oh::ID, "hotbar"),
            r.int(oh::ID, "delay") as u32,
            r.is_on(auto_totem::ID),
            rt.modules.offhand_since,
        )
    });
    let (on, want, hotbar, delay, totem_on, since) = o;
    if !on || since <= delay || game.station.is_some() || game.carried.is_some() {
        return;
    }
    // Auto Mend has the off hand while it mends (Force), or while it holds an item to mend.
    let mending = runtime::with(|rt| rt.registry.is_on(am::ID) && rt.registry.bool(am::ID, "force"));
    if mending || game.offhand.as_ref().is_some_and(mendable) && runtime::with(|rt| rt.registry.is_on(am::ID)) {
        return;
    }
    let have = game.offhand.as_ref().map(item);
    if have.as_deref().is_some_and(|h| oh::serves(h, &want)) {
        return;
    }
    if totem_on && have.as_deref() == Some("minecraft:totem_of_undying") {
        return;
    }
    let from = (HOTBAR..SLOTS)
        .chain((0..HOTBAR).filter(|&i| hotbar && i != game.selected))
        .find(|&i| game.stack_in(i).is_some_and(|s| oh::serves(&item(s), &want)));
    if let Some(from) = from
        && crate::game::mors_sort::tweak_click(game, from, 40, Input::Swap)
    {
        runtime::with(|rt| rt.modules.offhand_since = 0);
    }
}

/// Auto Replenish: a low or used-up hotbar stack topped up from the inventory.
fn auto_replenish(game: &mut Game<'_>) {
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(ar::ID),
            r.int(ar::ID, "min"),
            r.int(ar::ID, "delay") as u32,
            r.bool(ar::ID, "offhand"),
            r.bool(ar::ID, "unstackable"),
            r.list(ar::ID, "skip").to_vec(),
            rt.modules.replenish_since,
            rt.modules.hotbar_was.clone(),
        )
    });
    let (on, min, delay, offhand, unstackable, skip, since, was) = o;
    let now: [Option<String>; HOTBAR] = std::array::from_fn(|i| game.stack_in(i).map(item));
    runtime::with(|rt| rt.modules.hotbar_was = now.clone());
    if !on || since <= delay || !own_menu(game) {
        return;
    }
    let slot_of = |game: &Game<'_>, i: usize| {
        let s = if i == OFFHAND { game.offhand.as_ref() } else { game.stack_in(i) };
        ar::Slot {
            item: s.map(item),
            count: s.map_or(0, |s| s.count),
            max: s.map_or(0, |s| s.max_stack_size(game.items())),
        }
    };
    let mut targets: Vec<(usize, Option<String>)> = (0..HOTBAR).map(|i| (i, was[i].clone())).collect();
    if offhand {
        targets.push((OFFHAND, None));
    }
    for (to, was) in targets {
        let slot = slot_of(game, to);
        let Some(want) = ar::wants(&slot, was.as_deref(), min) else { continue };
        if listed(&skip, &want) {
            continue;
        }
        let here = if to == OFFHAND { game.offhand.clone() } else { game.stack_in(to).cloned() };
        let from = (HOTBAR..SLOTS).find(|&i| {
            game.stack_in(i).is_some_and(|s| match &here {
                Some(h) => s.same_item_same_components(h),
                None => item(s) == want,
            })
        });
        if let Some(from) = from {
            if slot.item.is_none()
                && !unstackable
                && game.stack_in(from).is_some_and(|s| s.max_stack_size(game.items()) == 1)
            {
                continue;
            }
            if put(game, from, to) {
                runtime::with(|rt| rt.modules.replenish_since = 0);
            }
            return;
        }
    }
}

/// Chest Stealer: a storage menu's stacks taken one by one, then the chest closed.
fn chest_stealer(game: &mut Game<'_>) {
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(cs::ID),
            r.int(cs::ID, "delay"),
            r.int(cs::ID, "start"),
            r.choice(cs::ID, "order") == "random",
            r.bool(cs::ID, "close"),
            r.list(cs::ID, "skip").to_vec(),
        )
    });
    let (on, delay, start, random, close, skip) = o;
    let storage = game.container.is_some()
        && game.carried.is_none()
        && game.remote.as_ref().is_some_and(|r| {
            r.menu.as_ref().is_some_and(|(_, n)| n.starts_with("minecraft:generic_") || n == "minecraft:shulker_box")
        });
    let due = runtime::with(|rt| rt.modules.stealer.step(on && storage, start, delay));
    if !due {
        return;
    }
    let size: usize = game.container_parts().iter().map(|(_, n)| n).sum();
    let full: Vec<usize> =
        (0..size).filter(|&i| game.slot_view(CONTAINER + i).is_some_and(|s| !listed(&skip, &item(&s)))).collect();
    let room = (0..SLOTS).any(|i| game.stack_in(i).is_none());
    let Some(next) = runtime::with(|rt| rt.modules.stealer.pick(&full, random)).filter(|_| room) else {
        if close {
            game.close_container();
            game.set_screen(Screen::Playing);
            game.capture(true);
        }
        return;
    };
    crate::game::mors_sort::tweak_click(game, CONTAINER + next, 0, Input::QuickMove);
}

/// Anti Drop's settings, while it is on and not bypassed by sneaking.
fn anti_drop(game: &Game<'_>) -> Option<(bool, Vec<String>)> {
    use ::mors::core::modules::anti_drop as ad;
    let o = runtime::try_with(|rt| {
        let r = &rt.registry;
        (r.is_on(ad::ID) && !r.panicked())
            .then(|| (r.bool(ad::ID, "all"), r.list(ad::ID, "items").to_vec(), r.bool(ad::ID, "sneak_bypass")))
    })??;
    let sneaking = game.has_shift_down() || game.keys.held(horizon_client::actions::Action::Sneak);
    (!(o.2 && sneaking)).then_some((o.0, o.1))
}

/// Anti Drop: whether the drop key's drop of the held stack is refused.
pub(in crate::game) fn keeps_held(game: &Game<'_>) -> bool {
    let Some((all, list)) = anti_drop(game) else { return false };
    game.stack_in(game.selected).is_some_and(|s| ::mors::core::modules::anti_drop::keeps(all, &list, &item(s)))
}

/// Anti Drop: whether these menu clicks would drop a kept item (a throw from its slot, or the
/// carried stack clicked outside the menu).
pub(in crate::game) fn keeps_in_menu(game: &Game<'_>, ops: &[(Option<usize>, i32, Input)]) -> bool {
    let Some((all, list)) = anti_drop(game) else { return false };
    let kept = |s: &ItemStack| ::mors::core::modules::anti_drop::keeps(all, &list, &item(s));
    ops.iter().any(|&(slot, _, input)| match (slot, input) {
        (Some(i), Input::Throw) => game.slot_view(i).is_some_and(|s| kept(&s)),
        (None, Input::Pickup) => game.carried.as_ref().is_some_and(|s| kept(s)),
        _ => false,
    })
}

/// Quiver: the first arrow the bow would shoot (inventory order: the hotbar, then the rest) made
/// a wanted one by swapping it there. Some(true): it is first; Some(false): a swap went out (or
/// the inventory is still moving), wait; None: no wanted arrow, or the off hand holds an arrow.
pub(in crate::game) fn quiver_arrange(game: &mut Game<'_>, wanted: &dyn Fn(&ItemStack) -> bool) -> Option<bool> {
    let arrow =
        |s: &ItemStack| matches!(&*s.item, "minecraft:arrow" | "minecraft:tipped_arrow" | "minecraft:spectral_arrow");
    if game.offhand.as_ref().is_some_and(arrow) {
        return None;
    }
    let w = (0..SLOTS).find(|&i| game.stack_in(i).is_some_and(|s| arrow(s) && wanted(s)))?;
    let first = (0..SLOTS).find(|&i| game.stack_in(i).is_some_and(arrow))?;
    if first == w {
        return Some(true);
    }
    if own_menu(game) && settled(game) {
        put(game, w, first);
    }
    Some(false)
}

/// Auto Smelter: with a furnace open, one shift click a settled tick: the output out, then fuel,
/// then something to smelt in.
fn auto_smelter(game: &mut Game<'_>) {
    use ::mors::core::modules::auto_smelter as sm;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(sm::ID) && !r.panicked()).then(|| {
            (
                r.list(sm::ID, "fuel").to_vec(),
                r.list(sm::ID, "smelt").to_vec(),
                r.bool(sm::ID, "off"),
                r.bool(sm::ID, "close"),
            )
        })
    });
    let Some((fuel, smelt, off, close)) = o else { return };
    let open = game.container.is_some()
        && game.carried.is_none()
        && game.remote.as_ref().is_some_and(|r| r.menu.as_ref().is_some_and(|(_, n)| sm::furnace(n)));
    if !open {
        return;
    }
    let find = |list: &[String]| (0..SLOTS).find(|&i| game.stack_in(i).is_some_and(|s| listed(list, &item(s))));
    let step = sm::next(
        game.slot_view(CONTAINER).is_none(),
        game.slot_view(CONTAINER + 1).is_none(),
        game.slot_view(CONTAINER + 2).is_some(),
        find(&fuel),
        find(&smelt),
    );
    match step {
        sm::Move::TakeOutput => {
            crate::game::mors_sort::tweak_click(game, CONTAINER + 2, 0, Input::QuickMove);
        }
        sm::Move::Put(slot) => {
            crate::game::mors_sort::tweak_click(game, slot, 0, Input::QuickMove);
        }
        sm::Move::Done => {
            let nothing_left = find(&smelt).is_none() && game.slot_view(CONTAINER).is_none();
            if nothing_left && close {
                game.close_container();
                game.set_screen(Screen::Playing);
                game.capture(true);
            }
            if nothing_left && off {
                runtime::with(|rt| {
                    if let Some(i) = rt.registry.index(sm::ID) {
                        rt.registry.set_on(i, false);
                    }
                    rt.registry.notify(
                        ::mors::core::NoticeKind::Info,
                        ::mors::core::lang::tr("Auto Smelter: nothing left to smelt").into_owned(),
                    );
                });
            }
        }
    }
}

/// Moves one item of the stack in `from` onto `to`, the rest back.
fn put_one(game: &mut Game<'_>, from: usize, to: usize) -> bool {
    crate::game::mors_sort::tweak_click(game, from, 0, Input::Pickup)
        && crate::game::mors_sort::tweak_click(game, to, 1, Input::Pickup)
        && {
            if game.carried.is_some() {
                crate::game::mors_sort::tweak_click(game, from, 0, Input::Pickup);
            }
            true
        }
}

/// Auto Brewer: with a brewing stand open (bottles 0-2, ingredient 3, fuel 4), one move a settled
/// tick: the bottles out, water bottles in, then each ingredient once the last is used up.
fn auto_brewer(game: &mut Game<'_>) {
    use ::mors::core::modules::auto_brewer::{self as ab, Step};
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ab::ID) && !r.panicked()).then(|| {
            (
                ab::ingredients(r.choice(ab::ID, "potion"), r.choice(ab::ID, "modifier"), r.choice(ab::ID, "form")),
                r.bool(ab::ID, "off"),
                r.bool(ab::ID, "close"),
                rt.modules.auto_brewer,
            )
        })
    });
    let set = |s: Step| runtime::with(|rt| rt.modules.auto_brewer = s);
    let Some((recipe, off, close)) = o.map(|(r, o, c, _)| (r, o, c)) else {
        set(Step::Take);
        return;
    };
    let step = runtime::with(|rt| rt.modules.auto_brewer);
    let open = game.container.is_some()
        && game.remote.as_ref().is_some_and(|r| {
            r.menu.as_ref().is_some_and(|(_, n)| n.trim_start_matches("minecraft:") == "brewing_stand")
        });
    if !open {
        set(Step::Take);
        return;
    }
    if game.carried.is_some() {
        return;
    }
    let out = |game: &mut Game<'_>, why: &str| {
        if close {
            game.close_container();
            game.set_screen(Screen::Playing);
            game.capture(true);
        }
        let why = why.to_owned();
        runtime::with(|rt| {
            if off && let Some(i) = rt.registry.index(ab::ID) {
                rt.registry.set_on(i, false);
            }
            rt.registry.notify(
                ::mors::core::NoticeKind::Info,
                ::mors::core::lang::trf("Auto Brewer: {why}", &[("why", &why)]),
            );
        });
        set(Step::Take);
    };
    let find =
        |game: &Game<'_>, want: &dyn Fn(&ItemStack) -> bool| (0..SLOTS).find(|&i| game.stack_in(i).is_some_and(want));
    let named = |name: &'static str| move |s: &ItemStack| s.item.trim_start_matches("minecraft:") == name;
    match step {
        Step::Take => match (0..3).find(|&i| game.slot_view(CONTAINER + i).is_some()) {
            Some(i) => {
                crate::game::mors_sort::tweak_click(game, CONTAINER + i, 0, Input::QuickMove);
            }
            None => set(Step::Fill),
        },
        Step::Fill => {
            let water = |s: &ItemStack| {
                &*s.item == "minecraft:potion"
                    && s.potion().is_some_and(|p| p.trim_start_matches("minecraft:") == "water")
            };
            match (0..3).find(|&i| game.slot_view(CONTAINER + i).is_none()) {
                Some(i) => match find(game, &water) {
                    Some(from) => {
                        put(game, from, CONTAINER + i);
                    }
                    None if i == 0 => out(game, &::mors::core::lang::tr("no water bottles left")),
                    None => set(Step::Add(0)),
                },
                None => set(Step::Add(0)),
            }
        }
        Step::Add(k) => {
            // The stand's brew time and fuel left (`BrewingStandBlockEntity.dataAccess`).
            let (brewing, fuel) = match game.container.and_then(|key| game.world.block_entities.get(&key)) {
                Some(horizon_client::containers::BlockEntity::Brewing(b)) => (b.brew_time > 0, b.fuel),
                _ => (false, 0),
            };
            if brewing || game.slot_view(CONTAINER + 3).is_some() {
                return;
            }
            if fuel == 0 && game.slot_view(CONTAINER + 4).is_none() {
                if let Some(from) = find(game, &named("blaze_powder")) {
                    put_one(game, from, CONTAINER + 4);
                    return;
                }
            }
            let Some(&next) = recipe.get(k) else {
                set(Step::Take);
                return;
            };
            match find(game, &named(next)) {
                Some(from) => {
                    put_one(game, from, CONTAINER + 3);
                    set(Step::Add(k + 1));
                }
                None => out(game, &::mors::core::lang::trf("no {item} left", &[("item", &next.replace('_', " "))])),
            }
        }
    }
}

/// Auto Crafter: with a crafting table open, each listed item's recipe placed by the recipe book
/// in turn, a result shift-clicked out.
fn auto_crafter(game: &mut Game<'_>) {
    use ::mors::core::modules::auto_crafter as ac;
    let Some((list, max, delay)) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ac::ID) && !r.panicked())
            .then(|| (r.list(ac::ID, "items").to_vec(), r.bool(ac::ID, "max"), r.int(ac::ID, "delay") as u32))
    }) else {
        return;
    };
    let window = game.remote.as_ref().and_then(|r| {
        r.menu.as_ref().filter(|(_, n)| n.trim_start_matches("minecraft:") == "crafting").map(|(id, _)| *id)
    });
    let Some(window) = window.filter(|_| game.carried.is_none()) else { return };
    let result = game.remote.as_ref().and_then(|r| r.craft_result.as_ref()).map(|s| s.item.to_string());
    let mut st = runtime::with(|rt| std::mem::take(&mut rt.modules.auto_crafter));
    if st.window != Some(window) {
        st = ac::State { recipes: std::mem::take(&mut st.recipes), window: Some(window), ..Default::default() };
    }
    let wanted = st.wanted(&list);
    let listed = |item: &str| wanted.iter().any(|w| w.1 == item);
    if st.wait > 0 {
        st.wait -= 1;
    } else if result.as_deref().is_some_and(listed) {
        // The crafting result is internal slot 200 (the grid is 100..109).
        crate::game::mors_sort::tweak_click(game, 200, 0, Input::QuickMove);
        st.misses = 0;
        st.wait = delay;
    } else if !wanted.is_empty() && st.misses < wanted.len() {
        let (recipe, _) = wanted[st.next % wanted.len()].clone();
        game.send(horizon_protocol::packets::play::Serverbound::PlaceRecipe(
            horizon_protocol::packets::recipes::PlaceRecipe { container: window, recipe, use_max: max },
        ));
        st.next = (st.next + 1) % wanted.len();
        st.misses += 1;
        st.wait = delay.max(1);
    }
    runtime::with(|rt| rt.modules.auto_crafter = st);
}

/// Item Scroller: the slots under the points dragged through since the last frame.
pub(in crate::game) fn scroller_hover(game: &Game<'_>, batch: &horizon_client::hud::HudBatch, _mouse: [f32; 2]) {
    use ::mors::core::modules::item_scroller as is;
    let points =
        runtime::with(|rt| if rt.registry.is_on(is::ID) { rt.modules.item_scroller.take_points() } else { Vec::new() });
    if points.is_empty() || !matches!(game.screen, Screen::Inventory) {
        return;
    }
    let slots: Vec<(usize, bool)> =
        points.iter().filter_map(|&(at, shift)| game.slot_at(batch, at[0], at[1]).map(|s| (s, shift))).collect();
    runtime::with(|rt| slots.into_iter().for_each(|(s, shift)| rt.modules.item_scroller.hover(s, shift)));
}

/// Item Scroller: the cursor dragged with a button down.
pub(in crate::game) fn scroller_drag(game: &Game<'_>, at: [f32; 2], modifiers: u32) {
    let shift = game.has_shift_down() || modifiers & 1 != 0;
    runtime::with(|rt| rt.modules.item_scroller.drag(at, shift));
}

/// Item Scroller: one passed slot shift-clicked a tick.
fn item_scroller(game: &mut Game<'_>) {
    use ::mors::core::modules::item_scroller as is;
    let open = matches!(game.screen, Screen::Inventory);
    let slot = runtime::with(|rt| {
        if !open || !rt.registry.is_on(is::ID) || rt.registry.panicked() {
            rt.modules.item_scroller.clear();
            return None;
        }
        let delay = rt.registry.int(is::ID, "delay") as u32;
        rt.modules.item_scroller.next(delay)
    });
    if let Some(slot) = slot.filter(|_| game.carried.is_none()) {
        crate::game::mors_sort::tweak_click(game, slot, 0, Input::QuickMove);
    }
}
