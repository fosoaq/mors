// Skin Changer: the skin a player is drawn in (its atlas key and whether the arms are slim).
fn mors_skin_changer(drawn: (String, bool), uuid: u128, game: &Game<'_>) -> (String, bool) {
    match ::mors::core::runtime::try_with(|rt| {
        ::mors::core::modules::skin_changer::skin(&rt.registry, uuid == game.remote.as_ref().map_or(0, |r| r.profile()))
    }) {
        Some(Some(changed)) => changed,
        _ => drawn,
    }
}
