//! Inventory Sort & Inventory Sweep, the game side. Added as `crate::game::mors_sort`.

use super::{Creative, Game, Screen};
use ::mors::core::modules::{inventory_sort as isort, inventory_sweep as isweep};
use ::mors::core::runtime;
use horizon_client::containers::BlockEntity;
use horizon_client::hud::{HudBatch, rgba};
use horizon_client::items::ItemStack;
use horizon_client::menu::Input;
use horizon_client::stations::hover_name;
use winit::event::MouseButton;

const SORT_BUTTON: f32 = 9.0;

fn storage_menu(name: &str) -> bool {
    name.starts_with("minecraft:generic_9x") || name == "minecraft:shulker_box"
}

fn parts(game: &Game<'_>, include_hotbar: bool) -> Vec<((f32, f32), Vec<usize>)> {
    if game.screen != Screen::Inventory || game.station.is_some() || game.mount_active() {
        return Vec::new();
    }
    let chest_like = if game.remote.is_some() {
        game.remote_storage_open() && game.remote_menu_type().is_some_and(storage_menu)
    } else {
        matches!(game.container_kind(), Some(BlockEntity::Chest(_)))
            && (game.chest_rows().is_some() || game.container_block_is_shulker())
    };
    let mut out = Vec::new();
    let container: Vec<usize> = game.slots().into_iter().filter(|s| (300..500).contains(s)).collect();
    if chest_like && !container.is_empty() {
        out.push(((160.0, 5.0), container));
    }
    let inv: Vec<usize> = if include_hotbar { (0..36).collect() } else { (9..36).collect() };
    out.push(((160.0, game.screen_height() - 95.0), inv));
    out
}

/// The pointer's place in GUI pixels.
fn cursor(game: &Game<'_>) -> (f32, f32) {
    (game.cursor.position.0 as f32, game.cursor.position.1 as f32)
}

/// One ordinary click on a game slot (Horizon's own mouse tweaks used to offer it): the server sees a player's click.
/// False when nothing took it.
pub(in crate::game) fn tweak_click(game: &mut Game<'_>, slot: usize, button: i32, input: Input) -> bool {
    if game.remote.is_some() {
        return game.remote_menu_ops(&[(Some(slot), button, input)]);
    }
    if !game.click_open_inventory(Some(slot), button, input) {
        return false;
    }
    if let Some(key) = game.container {
        game.container_changed(key);
    }
    true
}

fn inside((x, y): (f32, f32), (cx, cy): (f32, f32)) -> bool {
    cx >= x && cx < x + SORT_BUTTON && cy >= y && cy < y + SORT_BUTTON
}

pub(in crate::game) fn draw(game: &Game<'_>, batch: &mut HudBatch, ox: f32, oy: f32) -> core::ops::ControlFlow<()> {
    let (on, buttons, include_hotbar) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(isort::ID), r.bool(isort::ID, "buttons"), r.bool(isort::ID, "include_hotbar"))
    });
    if !on {
        return core::ops::ControlFlow::Continue(());
    }
    if buttons {
        let atlas = &game.gui.atlas;
        let (cx, cy) = cursor(game);
        for ((x, y), _) in parts(game, include_hotbar) {
            let (bx, by) = (ox + x, oy + y);
            let hovered = inside((bx, by), (cx, cy));
            let face = if hovered { rgba(220, 220, 220, 255) } else { rgba(160, 160, 160, 255) };
            batch.fill(atlas, bx, by, SORT_BUTTON, SORT_BUTTON, rgba(55, 55, 55, 255));
            batch.fill(atlas, bx + 1.0, by + 1.0, SORT_BUTTON - 2.0, SORT_BUTTON - 2.0, face);
            for (i, w) in [5.0, 4.0, 3.0].into_iter().enumerate() {
                batch.fill(atlas, bx + 2.0, by + 2.0 + 2.0 * i as f32, w, 1.0, rgba(55, 55, 55, 255));
            }
        }
    }
    core::ops::ControlFlow::Break(())
}

pub(in crate::game) fn press(game: &mut Game<'_>) -> core::ops::ControlFlow<bool> {
    sweep_press(game);
    let (on, buttons, include_hotbar) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(isort::ID), r.bool(isort::ID, "buttons"), r.bool(isort::ID, "include_hotbar"))
    });
    if !on || !buttons {
        return core::ops::ControlFlow::Continue(());
    }
    let Some(r) = game.renderer.as_ref() else {
        return core::ops::ControlFlow::Break(false);
    };
    let batch = HudBatch::new([r.config.width, r.config.height], game.settings.gui_scale_inputs());
    let (ox, oy) = game.inventory_origin(&batch);
    let hit = parts(game, include_hotbar).into_iter().find(|((x, y), _)| inside((ox + *x, oy + *y), cursor(game)));
    let Some((_, slots)) = hit else {
        return core::ops::ControlFlow::Break(false);
    };
    sort_slots(game, &slots);
    core::ops::ControlFlow::Break(true)
}

pub(in crate::game) fn key(game: &mut Game<'_>, name: Option<&str>) -> core::ops::ControlFlow<bool> {
    let (on, include_hotbar) =
        runtime::with(|rt| (rt.registry.is_on(isort::ID), rt.registry.bool(isort::ID, "include_hotbar")));
    if !on {
        return core::ops::ControlFlow::Continue(());
    }
    let expected = game.mod_key("horizon_inventory", "sort").map(|(key, _)| key).unwrap_or_default();
    if name.is_none_or(|n| n != expected) || game.recipe_search_focused() {
        return core::ops::ControlFlow::Break(false);
    }
    let ps = parts(game, include_hotbar);
    let hovered = game.inventory_target().0;
    let slots =
        ps.iter().find(|(_, sl)| hovered.is_some_and(|h| sl.contains(&h))).or(ps.first()).map(|(_, sl)| sl.clone());
    if let Some(slots) = slots {
        sort_slots(game, &slots);
        return core::ops::ControlFlow::Break(true);
    }
    core::ops::ControlFlow::Break(false)
}

fn slot_class(game: &Game<'_>, s: &ItemStack) -> u64 {
    let mut h = 14695981039346656037u64;
    for b in s.item.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(1099511628211);
    }
    let name = hover_name(&game.pack.names, s);
    for b in name.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(1099511628211);
    }
    let order = game.creative_screen.order_of(s).unwrap_or(usize::MAX) as u64;
    h ^ order.rotate_left(17)
}

fn sort_slots(game: &mut Game<'_>, slots: &[usize]) {
    if game.carried.is_some() {
        return;
    }
    let (order, merge) = runtime::with(|rt| {
        let r = &rt.registry;
        (isort::Order::from_choice(r.choice(isort::ID, "order")), r.bool(isort::ID, "merge_stacks"))
    });
    let items: Vec<Option<isort::SlotItem>> = slots
        .iter()
        .map(|&s| {
            game.slot_view(s).map(|st| isort::SlotItem {
                class: slot_class(game, &st),
                category: isort::item_category(&st.item),
                name: hover_name(&game.pack.names, &st),
                id: st.item.to_string(),
                count: u32::from(st.count),
                max_stack: game.max_stack(&st),
            })
        })
        .collect();
    for idx in isort::plan_sort(&items, order, merge) {
        if let Some(&slot) = slots.get(idx) {
            tweak_click(game, slot, 0, Input::Pickup);
        }
    }
}

fn sweep_settings() -> (bool, bool, f32) {
    runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(isweep::ID), r.bool(isweep::ID, "shift_drag"), r.int(isweep::ID, "step_px").clamp(2, 16) as f32)
    })
}

/// Inventory Sweep: a left press starts a new sweep at the slot under the cursor.
fn sweep_press(game: &Game<'_>) {
    let slot = game.inventory_target().0;
    let (cx, cy) = cursor(game);
    let pos = [cx, cy];
    runtime::with(|rt| rt.modules.inventory_sweep.press(pos, slot));
}

/// Inventory Sweep: each cursor move with the left button down quick-moves the slots on its way, once each.
/// The button is the physical one: in inventory screens the game does not set `left`.
pub(in crate::game) fn sweep_move(game: &mut Game<'_>) {
    let (on, shift_drag, step_px) = sweep_settings();
    if !on {
        return;
    }
    let (cx, cy) = cursor(game);
    let pos = [cx, cy];
    let sweeping = game.screen == Screen::Inventory
        && game.station.is_none()
        && !game.mount_active()
        && game.carried.is_none()
        && game.physical_buttons.contains(&MouseButton::Left)
        && (!shift_drag || game.has_shift_down());
    if !sweeping {
        runtime::with(|rt| rt.modules.inventory_sweep.skip(pos));
        return;
    }

    let Some(r) = game.renderer.as_ref() else { return };
    let batch = HudBatch::new([r.config.width, r.config.height], game.settings.gui_scale_inputs());
    let points = runtime::with(|rt| rt.modules.inventory_sweep.path(pos, step_px));
    for [px, py] in points {
        let Some(slot) = game.slot_at(&batch, px, py) else { continue };
        let new_slot = runtime::with(|rt| rt.modules.inventory_sweep.enter(slot));
        if new_slot && game.slot_view(slot).is_some() {
            tweak_click(game, slot, 0, Input::QuickMove);
        }
    }
}
