// Inventory Sort: draws Mors's sort buttons where Horizon's own sorting buttons used to be: after the slots and
// their highlights, right before the recipe book (the container screen's only call of it).
fn mors_sort_draw(game: &Game<'_>, batch: &mut HudBatch) {
    let (ox, oy) = game.inventory_origin(batch);
    let _ = crate::game::mors_sort::draw(game, batch, ox, oy);
}
