// Extended Firework: vanilla's boost taken back out of the velocity and given again with the
// module's numbers (this window's client only: the integrated server runs the same code).
fn mors_extended_firework(_done: (), game: &mut Game<'_>) {
    use ::mors::core::modules::extended_firework as ef;
    if game.remote.is_none() {
        return;
    }
    let Some(Some((speed, push, pull))) = ::mors::core::runtime::try_with(|rt| {
        let r = &rt.registry;
        (r.is_on(ef::ID) && !r.panicked())
            .then(|| (r.float(ef::ID, "speed"), r.float(ef::ID, "push"), r.float(ef::ID, "pull")))
    }) else {
        return;
    };
    let look = horizon_world::view_direction::view_vector(game.pitch, game.yaw);
    let Some(p) = game.player.as_mut() else { return };
    if !p.fall_flying {
        return;
    }
    let v = &mut p.velocity;
    v.x = ef::boosted(ef::before(v.x, look.x), look.x, push, speed, pull);
    v.y = ef::boosted(ef::before(v.y, look.y), look.y, push, speed, pull);
    v.z = ef::boosted(ef::before(v.z, look.z), look.z, push, speed, pull);
}
