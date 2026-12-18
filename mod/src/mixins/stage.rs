// One stage of a world view: the modules' scene at AfterLevel.
fn mors_stage(
    game: &Game<'_>,
    stage: mod_api::RenderLevelStage,
    draw: &mut horizon_client::world_geometry::WorldGeometry,
) {
    crate::game::mors_world::stage(game, stage, draw);
}
