// The player's body set for this tick: No Slow lifts the item-use slowdown.
fn mors_no_slow(game: &mut Game<'_>) {
    crate::game::mors_movement::no_slow(game);
}
