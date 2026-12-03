// No Pose's Sneak height: the client's own sneaking box of an older version.
fn mors_sneak_height(game: &Game<'_>, entity: mod_api::EntityRef, pose: mod_api::Pose, size: &mut [f32; 3]) {
    if pose != mod_api::Pose::Crouching || game.remote.as_ref().map(|r| r.entity_id as u32) != Some(entity.id()) {
        return;
    }
    let scale = game.player.as_ref().map_or(1.0, |p| p.scale);
    if let Some(s) = ::mors::sneak_size(scale) {
        *size = s;
    }
}
