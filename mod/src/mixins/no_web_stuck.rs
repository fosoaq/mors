// No Web: a berry bush's or powder snow's slowdown skipped for the local player, as chosen.
fn mors_no_web_stuck(world: &MotionWorld<'_, '_, '_>, multiplier: &Vec3) -> ::core::ops::ControlFlow<()> {
    if world.player.client_side {
        let by = ::mors::core::modules::no_web::stuck_by(multiplier.y);
        if by != ::mors::core::modules::no_web::Stuck::Other && ::mors::no_web(by, false) {
            return ::core::ops::ControlFlow::Break(());
        }
    }
    ::core::ops::ControlFlow::Continue(())
}
