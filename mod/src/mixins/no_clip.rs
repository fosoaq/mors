// NoClip: the local player's own moves pass through everything.
fn mors_no_clip(world: &MotionWorld<'_, '_, '_>, no_physics: bool) -> bool {
    no_physics || (world.player.client_side && ::mors::no_clip(world.player.entity_id))
}
