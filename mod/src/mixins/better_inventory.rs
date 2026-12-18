// Better Inventory: the time left on an item cooling down, over its icon after its decorations.
fn mors_better_inventory(
    _done: (),
    game: &Game<'_>,
    batch: &mut HudBatch,
    stack: &horizon_client::items::ItemStack,
    x: f32,
    y: f32,
) {
    use ::mors::core::modules::better_inventory as bi;
    let Some(Some((mode, scale, color))) = ::mors::core::runtime::try_with(|rt| {
        let r = &rt.registry;
        (r.is_on(bi::ID) && !r.panicked())
            .then(|| (r.choice(bi::ID, "mode").to_owned(), r.float(bi::ID, "scale") as f32, r.color(bi::ID, "color")))
    }) else {
        return;
    };
    let info = game.items().get(&stack.item);
    let group = horizon_client::cooldowns::group(stack, info.and_then(|i| i.use_cooldown.as_ref()));
    let Some(left) = game.cooldowns.remaining().find(|(g, _)| ***g == *group).map(|(_, t)| t) else { return };
    let percent = game.cooldowns.percent(&group, 0.0);
    if percent <= 0.0 {
        return;
    }
    let text = bi::text(&mode, left, percent);
    let w = game.native_text_width(batch, &text) * scale;
    let at = [x + 8.0 - w / 2.0, y];
    let start = batch.vertices.len();
    game.native_text(batch, &text, at, color.rotate_right(8), true);
    if (scale - 1.0).abs() > f32::EPSILON {
        batch.scale_since(start, at[0], at[1], scale, scale);
    }
}
