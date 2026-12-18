// Phase, Avoid Hazards, Block Walk, Collisions: a block's shape as the local player's move meets it.
fn mors_block_shape(subject: &ShapeSubject, state: BlockStateId, p: BlockPos, shape: VoxelShape) -> VoxelShape {
    if !subject.client {
        return shape;
    }
    use ::mors::core::modules::shapes::Shape;
    match ::mors::shape(
        subject.entity_id,
        state.0,
        [p.x, p.y, p.z],
        subject.position.y,
        subject.on_ground,
        subject.sneaking,
    ) {
        None => shape,
        Some(Shape::Full) => VoxelShape::block(),
        Some(Shape::Empty) => VoxelShape::empty(),
        Some(Shape::Cap) => {
            VoxelShape::from_box(Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.25, 1.0))).unwrap_or(shape)
        }
    }
}
