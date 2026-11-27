// The watermark in the top left corner of the HUD.
fn mors_watermark(game: &Game<'_>, batch: &mut HudBatch) {
    game.native_text(batch, ::mors::WATERMARK, [4.0, 4.0], 0xFFFF_FFFF, true);
}
