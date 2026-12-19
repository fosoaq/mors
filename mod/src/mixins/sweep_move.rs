// Inventory Sweep: the cursor moves over an inventory screen.
fn mors_sweep_move(game: &mut Game<'_>) {
    crate::game::mors_sort::sweep_move(game);
}
