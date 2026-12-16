// Silent Sneak: drops added sneak before interacting with an entity.
fn mors_silent_use_mob(game: &mut Game<'_>) {
    crate::game::remote::mors_stealth::before_use(game, false);
}
