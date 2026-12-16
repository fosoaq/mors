// Inventory Sort: draws Mors's sort buttons in place of Horizon's built-in buttons.
fn mors_sort_draw(game: &Game<'_>, batch: &mut HudBatch, ox: f32, oy: f32) -> core::ops::ControlFlow<()> {
    crate::game::mors_sort::draw(game, batch, ox, oy)
}
