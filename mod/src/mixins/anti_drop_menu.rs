// Anti Drop: a menu click that would drop a kept item is refused.
fn mors_anti_drop_menu(game: &Game<'_>, ops: &[(Option<usize>, i32, Input)]) -> core::ops::ControlFlow<bool> {
    if crate::game::remote::mors_inventory::keeps_in_menu(game, ops) {
        core::ops::ControlFlow::Break(false)
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
