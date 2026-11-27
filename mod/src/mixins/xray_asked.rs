// Whether the game asks every state for its hidden table: also while X-Ray hides any.
fn mors_xray_asked(asked: bool) -> bool {
    asked || crate::game::mors_render::xray_asked()
}
