// Entity event 35 (a totem used), after the game showed it: Auto Totem refills the off hand.
fn mors_totem(_done: (), game: &mut Game<'_>, id: i32) {
    crate::game::mors_player::popped(game, id);
}
