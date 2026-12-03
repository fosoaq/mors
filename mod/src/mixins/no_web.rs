// No Web: the cobweb's slowdown skipped for the local player's own moves.
fn mors_no_web(world: &MotionWorld<'_, '_, '_>) -> ::core::ops::ControlFlow<()> {
    if world.player.client_side && ::mors::no_web(::mors::core::modules::no_web::Stuck::Other, true) {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
