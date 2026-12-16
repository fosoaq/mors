// Enchant Reveal: blocks clicking an enchanting offer while multiple XP seeds still fit.
fn mors_enchant_guard(game: &Game<'_>, button: usize) -> core::ops::ControlFlow<()> {
    if crate::game::mors_enchant::locked(game, button) {
        core::ops::ControlFlow::Break(())
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
