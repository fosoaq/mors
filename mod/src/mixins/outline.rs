// An entity's outline colour: ESP's glow.
fn mors_outline(entity_id: u32, outline: &mut Option<u32>) {
    crate::game::mors_world::outline(entity_id, outline);
}
