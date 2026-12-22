// Inventory Sort: handles left-clicking custom sort buttons (the press ends there when one was hit).
fn mors_sort_press(game: &mut Game<'_>, right: bool) -> core::ops::ControlFlow<()> {
    if right {
        return core::ops::ControlFlow::Continue(());
    }
    match crate::game::mors_sort::press(game) {
        core::ops::ControlFlow::Break(true) => core::ops::ControlFlow::Break(()),
        _ => core::ops::ControlFlow::Continue(()),
    }
}
