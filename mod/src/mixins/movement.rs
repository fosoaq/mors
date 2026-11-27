// The movement keys leaving the input: Sprint.
fn mors_movement(keys: horizon_client::sprint::Keys, game: &Game<'_>) -> horizon_client::sprint::Keys {
    crate::game::mors_movement::keys(game, keys)
}
