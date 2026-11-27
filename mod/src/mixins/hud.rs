// The HUD: watermark, module list, notices.
fn mors_hud(game: &Game<'_>, batch: &mut HudBatch, corners: &mut horizon_client::extras_hud::Corners) {
    crate::game::mors_bus::hud(game, batch, corners);
}
