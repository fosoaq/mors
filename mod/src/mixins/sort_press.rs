// Inventory Sort: handles left-clicking custom sort buttons.
fn mors_sort_press(game: &mut Game<'_>) -> core::ops::ControlFlow<bool> {
    crate::game::mors_sort::press(game)
}
