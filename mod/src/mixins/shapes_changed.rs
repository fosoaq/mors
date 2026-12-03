// Phase, Avoid Hazards, Block Walk, Collisions: whether the local player's move meets changed shapes.
fn mors_shapes_changed(subject: &ShapeSubject, changed: bool) -> bool {
    changed || (subject.client && ::mors::shapes_active(subject.entity_id))
}
