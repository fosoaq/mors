// Silent Sneak: drops added sneak before clicking a block so containers/doors open cleanly.
fn mors_silent_use_block(game: &mut Game<'_>) {
    crate::game::remote::mors_stealth::before_use(game, true);
}
