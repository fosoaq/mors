// Inventory Sort: handles the sort hotkey over the hovered container or inventory.
fn mors_sort_key(game: &mut Game<'_>, key: KeyCode) -> core::ops::ControlFlow<Result<bool>> {
    match crate::game::mors_sort::key(game, horizon_client::keybinds::key_name(key)) {
        core::ops::ControlFlow::Break(true) => core::ops::ControlFlow::Break(Ok(true)),
        _ => core::ops::ControlFlow::Continue(()),
    }
}
