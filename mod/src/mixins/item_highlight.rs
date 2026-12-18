// Item Highlight: a shade over a listed item's icon, drawn before its decorations.
fn mors_item_highlight(
    game: &Game<'_>,
    batch: &mut HudBatch,
    stack: &horizon_client::items::ItemStack,
    x: f32,
    y: f32,
) {
    use ::mors::core::modules::item_highlight as ih;
    let color = ::mors::core::runtime::try_with(|rt| {
        let r = &rt.registry;
        (r.is_on(ih::ID) && !r.panicked() && ih::listed(r.list(ih::ID, "items"), &stack.item))
            .then(|| r.color(ih::ID, "color"))
    })
    .flatten();
    if let Some(color) = color {
        game.native_fill(batch, [x, y, 16.0, 16.0], color.rotate_right(8));
    }
}
