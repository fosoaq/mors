// Anti Drop: the drop key does nothing while the held item is kept.
fn mors_anti_drop_held(game: &Game<'_>) -> core::ops::ControlFlow<()> {
    if crate::game::remote::mors_inventory::keeps_held(game) {
        core::ops::ControlFlow::Break(())
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
