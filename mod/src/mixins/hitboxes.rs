// Hitboxes: the crosshair's mob pick with the grown boxes, while Hitboxes grows some.
fn mors_hitboxes(game: &Game<'_>, reach: f64) -> core::ops::ControlFlow<Option<(usize, f64, [f64; 3])>> {
    match crate::game::remote::mors_combat::hitbox_pick(game, reach) {
        Some(hit) => core::ops::ControlFlow::Break(hit),
        None => core::ops::ControlFlow::Continue(()),
    }
}
