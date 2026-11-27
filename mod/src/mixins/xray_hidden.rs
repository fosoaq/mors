// A state the game asks about: hidden unless X-Ray keeps it.
fn mors_xray_hidden(state: BlockStateId, hidden: &mut bool) {
    if crate::game::mors_render::xray_hides(state) {
        *hidden = true;
    }
}
