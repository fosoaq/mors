// Every key down and up, for binds.
fn mors_key(game: &mut Game<'_>, key: &str, action: mod_api::KeyAction) {
    crate::game::mors_bus::key(game, key, action);
}
